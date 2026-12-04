let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  system = import (pkgs.path + "/nixos/lib/eval-config.nix") {
    system = pkgs.stdenv.hostPlatform.system;
    modules = [ ./demo-module.nix (pkgs.path + "/nixos/modules/virtualisation/qemu-vm.nix") ];
  };
in {
  vm = system.config.system.build.vm;
  test = pkgs.testers.runNixOSTest {
    name = "commons-interactive-demo";
    enableOCR = true;
    nodes.machine = { ... }: {
      imports = [ ./demo-module.nix ];
      environment.systemPackages = [ pkgs.libsecret ];
    };
    testScript = ''
      machine.start()
      machine.wait_for_unit("commons-demo-seed.service")
      machine.wait_for_unit("display-manager.service")
      machine.wait_until_succeeds("pgrep -u demo -f /bin/commons-desktop", timeout=120)
      machine.succeed("test -s /home/demo/Invitation.txt")
      machine.wait_until_succeeds("su -s /bin/sh demo -c 'DISPLAY=:0 XAUTHORITY=/home/demo/.Xauthority xdotool search --onlyvisible --name Commons'")
      machine.wait_for_text("Conversations belong here", timeout=60)
      session = "su -s /bin/sh demo -c "
      import shlex
      def desktop(command):
          return machine.succeed(session + shlex.quote("export DISPLAY=:0 XAUTHORITY=/home/demo/.Xauthority DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1100/bus; " + command))
      assert desktop("xclip -selection clipboard -o") == machine.succeed("cat /home/demo/Invitation.txt")
      desktop("printf fixture-probe | secret-tool store --label=demo-test application commons-demo-test")
      machine.screenshot("interactive-demo")
      before = machine.succeed("commonsctl node-identity").strip()
      machine.shutdown()
      machine.start()
      machine.wait_for_unit("commons-demo-seed.service")
      machine.wait_until_succeeds("pgrep -u demo -f /bin/commons-desktop", timeout=120)
      machine.wait_for_text("Conversations belong here", timeout=60)
      assert desktop("secret-tool lookup application commons-demo-test").strip() == "fixture-probe"
      assert machine.succeed("commonsctl node-identity").strip() == before
    '';
  };
}
