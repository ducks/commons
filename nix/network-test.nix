let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  desktop = import ./desktop-package.nix { inherit pkgs; };
  tls = import ./fixture-tls.nix { inherit pkgs; names = [ "community" ]; };
  participant = { ... }: {
    imports = [ ./modules/desktop.nix ];
    programs.commons.desktop = { enable = true; package = desktop; };
    security.pki.certificateFiles = [ "${tls}/ca.pem" ];
    users.users.member = { isNormalUser = true; uid = 1100; };
    environment.systemPackages = with pkgs; [ python3 dbus glib gnome-keyring ];
    environment.etc."native_desktop.py".source = ../tests/native_desktop.py;
    environment.etc."network-client.py".source = ../tests/network-client.py;
    fonts.packages = [ pkgs.noto-fonts ];
    systemd.services.desktop-member = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig = { User = "member"; RuntimeDirectory = "commons-test-member"; };
      path = with pkgs; [ xorg-server openbox dbus webkitgtk_4_1 gnome-keyring ];
      environment = {
        DISPLAY = ":11"; XDG_RUNTIME_DIR = "/run/commons-test-member";
        TAURI_WEBVIEW_AUTOMATION = "true"; LIBGL_ALWAYS_SOFTWARE = "1";
        WEBKIT_DISABLE_DMABUF_RENDERER = "1";
      };
      script = ''
        Xvfb :11 -screen 0 1280x1000x24 -nolisten tcp -ac &
        for attempt in $(seq 1 100); do test -S /tmp/.X11-unix/X11 && break; sleep 0.1; done
        openbox &
        exec dbus-run-session -- ${pkgs.bash}/bin/bash -c 'printf fixture-password | gnome-keyring-daemon --unlock --components=secrets --control-directory=/run/commons-test-member/keyring; exec WebKitWebDriver --port=4445 --host=127.0.0.1'
      '';
    };
    virtualisation.memorySize = 4096;
    virtualisation.cores = 2;
    system.stateVersion = "26.05";
  };
in pkgs.testers.runNixOSTest {
  name = "commons-network-qualification";
  nodes = {
    community = { ... }: {
      imports = [ ./modules/collaboration.nix ];
      services.commons.collaboration = {
        enable = true;
        network = { enable = true; hostName = "community"; certificateFile = "${tls}/cert.pem"; keyFile = "${tls}/key.pem"; };
      };
      users.users.operator = { isNormalUser = true; uid = 1200; extraGroups = [ "commons-members" ]; };
      virtualisation.memorySize = 1024;
      virtualisation.cores = 2;
      system.stateVersion = "26.05";
    };
    alice = participant;
    bob = participant;
  };
  testScript = builtins.readFile ../tests/network-qualification.py;
}
