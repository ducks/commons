let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  desktop = import ./desktop-package.nix { inherit pkgs; };
  accessibility = pkgs.writeShellScriptBin "commons-accessibility-test" ''
    export GI_TYPELIB_PATH="${pkgs.glib.out}/lib/girepository-1.0:${pkgs.at-spi2-core}/lib/girepository-1.0:${pkgs.gobject-introspection}/lib/girepository-1.0"
    exec ${pkgs.python3.withPackages (ps: [ ps.pygobject3 ])}/bin/python3 /etc/accessibility-native.py
  '';
  session = user: display: port: {
    wantedBy = [ "multi-user.target" ];
    serviceConfig = { User = user; RuntimeDirectory = "commons-test-${user}"; };
    path = with pkgs; [ xorg.xorgserver openbox dbus glib webkitgtk_4_1 ];
    environment = {
      DISPLAY = display; XDG_RUNTIME_DIR = "/run/commons-test-${user}";
      TAURI_WEBVIEW_AUTOMATION = "true"; LIBGL_ALWAYS_SOFTWARE = "1";
      WEBKIT_DISABLE_DMABUF_RENDERER = "1";
      XDG_DATA_DIRS = "${pkgs.at-spi2-core}/share:/run/current-system/sw/share";
    };
    script = ''
      Xvfb ${display} -screen 0 1280x900x24 -nolisten tcp -ac &
      for attempt in $(seq 1 100); do test -S /tmp/.X11-unix/X''${DISPLAY#:} && break; sleep 0.1; done
      openbox &
      exec dbus-run-session -- ${pkgs.runtimeShell} -eu -c '
        printf %s "$DBUS_SESSION_BUS_ADDRESS" > "$XDG_RUNTIME_DIR/bus-address"
        gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled "<true>"
        gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status ScreenReaderEnabled "<true>"
        exec WebKitWebDriver --port=${port} --host=127.0.0.1
      '

    '';
  };
in pkgs.testers.runNixOSTest {
  name = "commons-desktop";
  nodes.machine = { ... }: {
    imports = [ ./modules/collaboration.nix ./modules/desktop.nix ];
    services.commons.collaboration.enable = true;
    programs.commons.desktop = { enable = true; package = desktop; };
    users.users.alice = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
    users.users.bob = { isNormalUser = true; uid = 1101; extraGroups = [ "commons-members" ]; };
    users.users.helper = { isSystemUser = true; uid = 1110; group = "commons-members"; };
    systemd.services.desktop-alice = session "alice" ":11" "4445";
    systemd.services.desktop-bob = session "bob" ":12" "4446";
    environment.systemPackages = with pkgs; [ python3 accessibility at-spi2-core dbus glib xorg.xwininfo xdotool scrot desktop-file-utils ];
    environment.etc."desktop-native.py".source = ../tests/desktop-native.py;
    environment.etc."usability-native.py".source = ../tests/usability-native.py;
    environment.etc."accessibility-native.py".source = ../tests/accessibility-native.py;
    environment.etc."navigation-native.py".source = ../tests/navigation-native.py;
    environment.etc."composing-native.py".source = ../tests/composing-native.py;
    fonts.packages = [ pkgs.noto-fonts ];
    virtualisation.memorySize = 6144;
    virtualisation.cores = 4;
    system.stateVersion = "26.05";
  };
  testScript = ''
    import json, shlex
    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("postgresql.service")
    alice = json.loads(machine.succeed("commonsctl bind-user alice"))
    bob = json.loads(machine.succeed("commonsctl bind-user bob"))
    helper = json.loads(machine.succeed("commonsctl bind-bot helper"))
    def call(user, *args):
        return json.loads(machine.succeed("su -s /bin/sh " + user + " -c " + shlex.quote("commonsctl " + shlex.join(args))))
    channel = call("alice", "create-channel", "Workshop")
    space = call("alice", "create-space", "Ideas and decisions")
    for scope in (channel["id"], space["id"]):
        for principal in (bob["principal_id"], helper["principal_id"]):
            machine.succeed("su -s /bin/sh alice -c " + shlex.quote("commonsctl set-member " + scope + " " + principal + " member"))
    seed = json.dumps({"alice":alice,"bob":bob,"helper":helper,"channel":channel,"space":space})
    machine.succeed("printf %s " + shlex.quote(seed) + " > /tmp/desktop-seed.json")
    machine.wait_for_open_port(4445)
    machine.wait_for_open_port(4446)
    machine.succeed("desktop-file-validate /run/current-system/sw/share/applications/commons.desktop")
    try:
        machine.succeed("python3 /etc/desktop-native.py", timeout=600)
    except Exception:
        print(machine.succeed("journalctl -u commons-collaboration -u desktop-alice -u desktop-bob --no-pager -n 150"))
        raise
    machine.copy_from_vm("/tmp/commons-screenshots", "screenshots")
    machine.copy_from_vm("/tmp/commons-atspi.json", "accessibility")
  '';
}
