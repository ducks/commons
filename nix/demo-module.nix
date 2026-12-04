{ config, lib, pkgs, ... }:
let
  desktop = import ./desktop-package.nix { inherit pkgs; };
  tls = import ./fixture-tls.nix { inherit pkgs; names = [ "commons.demo" ]; };
  start = pkgs.writeShellScript "commons-demo-desktop" ''
    ${pkgs.xorg.xsetroot}/bin/xsetroot -solid '#244c46'
    printf commons-demo | ${pkgs.gnome-keyring}/bin/gnome-keyring-daemon --unlock --components=secrets --control-directory="$XDG_RUNTIME_DIR/commons-demo-keyring"
    ${pkgs.xclip}/bin/xclip -selection clipboard -i /home/demo/Invitation.txt
    ${pkgs.xterm}/bin/xterm -title 'Commons demo instructions' -geometry 48x34+1110+20 -fa monospace -fs 12 -e ${pkgs.bash}/bin/bash -c 'cat /etc/commons-demo-guide; exec bash' &
    exec ${desktop}/bin/commons-desktop
  '';
in {
  imports = [ ./modules/collaboration.nix ./modules/desktop.nix ];
  services.commons.collaboration = {
    enable = true;
    network = { enable = true; hostName = "commons.demo"; certificateFile = "${tls}/cert.pem"; keyFile = "${tls}/key.pem"; };
  };
  programs.commons.desktop = { enable = true; package = desktop; };
  security.pki.certificateFiles = [ "${tls}/ca.pem" ];
  networking.hosts."127.0.0.1" = [ "commons.demo" ];
  networking.hostName = "commons-demo";
  users.users.demo = { isNormalUser = true; uid = 1100; initialPassword = "commons-demo"; extraGroups = [ "wheel" ]; };
  users.users.operator = { isNormalUser = true; uid = 1200; extraGroups = [ "commons-members" ]; };
  security.sudo.wheelNeedsPassword = false;
  services.xserver.enable = true;
  services.gnome.gnome-keyring.enable = true;
  services.xserver.displayManager.lightdm.enable = true;
  services.xserver.windowManager.openbox.enable = true;
  services.displayManager.autoLogin = { enable = true; user = "demo"; };
  services.displayManager.defaultSession = "none+openbox";
  services.xserver.displayManager.sessionCommands = ''
    ${start} &
  '';
  environment.systemPackages = with pkgs; [ python3 xterm xclip xdotool gnome-keyring dbus glib ];
  environment.etc."commons-demo-guide".text = ''
    COMMONS NETWORK DEMO

    This disposable VM hosts a community
    and a native desktop. The desktop joins
    as a remote participant, without a
    local collaboration account binding.

    1. Click Add community.
    2. Enter https://commons.demo
    3. Inspect and accept the identity.
    4. Paste the invitation with Ctrl+V.
    5. Click Accept identity and join.

    The invitation is already on your
    clipboard, and in ~/Invitation.txt.
    It is renewed on each boot.

    Try Workshop chat, Ideas forum, and
    your profile/settings. Saved sessions
    survive reboot in the fixture keyring.

    This is not a production image.
    Demo password: commons-demo
    Terminal administration: sudo commonsctl
  '';
  systemd.services.commons-demo-seed = {
    wantedBy = [ "multi-user.target" ];
    after = [ "commons-collaboration.service" ];
    requires = [ "commons-collaboration.service" ];
    before = [ "display-manager.service" ];
    path = [ config.services.commons.collaboration.package pkgs.python3 pkgs.util-linux ];
    serviceConfig = { Type = "oneshot"; RemainAfterExit = true; StateDirectory = "commons-demo"; UMask = "0077"; };
    script = ''
      python3 ${../scripts/demo-seed.py}
    '';
  };
  fonts.packages = [ pkgs.noto-fonts ];
  virtualisation.memorySize = lib.mkDefault 4096;
  virtualisation.cores = lib.mkDefault 2;
  virtualisation.diskSize = lib.mkDefault 8192;
  virtualisation.resolution = { x = 1680; y = 1050; };
  environment.variables.WEBKIT_DISABLE_DMABUF_RENDERER = "1";
  environment.variables.LIBGL_ALWAYS_SOFTWARE = "1";
  system.stateVersion = "26.05";
}
