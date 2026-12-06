let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  desktop = import ./desktop-package.nix { inherit pkgs; };
  tls = import ./fixture-tls.nix { inherit pkgs; names = [ "alice" ]; };
  participant = { ... }: {
    imports = [ ./modules/desktop.nix ];
    programs.commons.desktop = { enable = true; package = desktop; };
    users.users.demo = { isNormalUser = true; uid = 1100; initialPassword = "commons-demo"; extraGroups = [ "wheel" ]; };
    security.sudo.wheelNeedsPassword = false;
    security.pki.certificateFiles = [ "${tls}/ca.pem" ];
    services.xserver.enable = true;
    services.xserver.displayManager.lightdm.enable = true;
    services.xserver.windowManager.openbox.enable = true;
    services.displayManager.autoLogin = { enable = true; user = "demo"; };
    services.displayManager.defaultSession = "none+openbox";
    services.gnome.gnome-keyring.enable = true;
    services.xserver.displayManager.sessionCommands = ''
      printf commons-demo | ${pkgs.gnome-keyring}/bin/gnome-keyring-daemon --unlock --components=secrets --control-directory="$XDG_RUNTIME_DIR/commons-showcase-keyring"
      ${pkgs.xterm}/bin/xterm -title 'Commons Linux console' -geometry 52x34+1110+20 -fa monospace -fs 11 -e ${pkgs.bash}/bin/bash -c 'hostname; ip -brief address; echo; echo "Commons: two independent Linux machines"; echo "Alice hosts the community; Bob connects over HTTPS."; echo "Try: systemctl status commons-collaboration"; exec bash' &
      ${pkgs.webkitgtk_4_1}/bin/WebKitWebDriver --port=4445 --host=127.0.0.1 &
    '';
    environment.variables = {
      TAURI_WEBVIEW_AUTOMATION = "true";
      WEBKIT_DISABLE_DMABUF_RENDERER = "1";
      LIBGL_ALWAYS_SOFTWARE = "1";
    };
    environment.systemPackages = with pkgs; [ python3 xterm xdotool dbus glib ];
    environment.etc."native_desktop.py".source = ../tests/native_desktop.py;
    environment.etc."showcase-client.py".source = ../tests/showcase-client.py;
    fonts.packages = [ pkgs.noto-fonts ];
    virtualisation.memorySize = 4096;
    virtualisation.cores = 2;
    virtualisation.resolution = { x = 1680; y = 1050; };
    system.stateVersion = "26.05";
  };
in pkgs.testers.runNixOSTest {
  name = "commons-network-showcase";
  nodes = {
    alice = { ... }: {
      imports = [ participant ./modules/collaboration.nix ];
      users.users.operator = { isNormalUser = true; uid = 1200; extraGroups = [ "commons-members" ]; };
      services.commons.collaboration = {
        enable = true;
        network = { enable = true; hostName = "alice"; certificateFile = "${tls}/cert.pem"; keyFile = "${tls}/key.pem"; };
      };
    };
    bob = participant;
  };
  testScript = builtins.readFile ../tests/showcase.py;
}
