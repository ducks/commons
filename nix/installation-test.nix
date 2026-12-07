let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
in pkgs.testers.runNixOSTest {
  name = "commons-nixos-installation";
  nodes = {
    acme = { ... }: {
      imports = [ (pkgs.path + "/nixos/tests/common/acme/server") ];
      virtualisation.memorySize = 512;
    };
    community = { lib, ... }: {
      imports = [ ../examples/nixos/server.nix (pkgs.path + "/nixos/tests/common/acme/client") ];
      services.commons.collaboration.network.hostName = lib.mkForce "community.test";
      security.acme.defaults.email = lib.mkForce "operator@example.test";
      # Force a new order when the test explicitly invokes renewal.
      security.acme.certs."community.test".validMinDays = 9999;
      networking.domain = "test";
      environment.systemPackages = with pkgs; [ curl openssl ];
      virtualisation.memorySize = 1024;
      virtualisation.cores = 2;
      system.stateVersion = "26.05";
    };
    desktop = { nodes, ... }: {
      imports = [ ../examples/nixos/desktop.nix ];
      security.pki.certificateFiles = [ nodes.acme.test-support.acme.caCert ];
      users.users.member = { isNormalUser = true; uid = 1100; };
      environment.systemPackages = with pkgs; [ python3 curl openssl dbus glib ];
      environment.etc."native_desktop.py".source = ../tests/native_desktop.py;
      environment.etc."showcase-client.py".source = ../tests/showcase-client.py;
      fonts.packages = [ pkgs.noto-fonts ];
      # Test-only graphical automation, never part of the installation examples.
      systemd.services.desktop-member = {
        serviceConfig = { User = "member"; RuntimeDirectory = "commons-test-member"; };
        path = with pkgs; [ xorg-server openbox dbus webkitgtk_4_1 gnome-keyring ];
        environment = {
          DISPLAY = ":11"; XDG_RUNTIME_DIR = "/run/commons-test-member";
          TAURI_WEBVIEW_AUTOMATION = "true"; LIBGL_ALWAYS_SOFTWARE = "1";
          WEBKIT_DISABLE_DMABUF_RENDERER = "1";
          SSL_CERT_FILE = "/tmp/installation-trust.pem";
        };
        script = ''
          Xvfb :11 -screen 0 1280x1050x24 -nolisten tcp -ac &
          for attempt in $(seq 1 100); do test -S /tmp/.X11-unix/X11 && break; sleep 0.1; done
          openbox &
          exec dbus-run-session -- ${pkgs.bash}/bin/bash -c 'printf fixture-password | gnome-keyring-daemon --unlock --components=secrets --control-directory=/run/commons-test-member/keyring; exec WebKitWebDriver --port=4445 --host=127.0.0.1'
        '';
      };
      virtualisation.memorySize = 4096;
      virtualisation.cores = 2;
      system.stateVersion = "26.05";
    };
  };
  testScript = builtins.readFile ../tests/installation.py;
}
