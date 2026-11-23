let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
in pkgs.testers.runNixOSTest {
  name = "commons-documents";
  nodes.machine = { ... }: {
    imports = [ ./modules/documents.nix ];
    services.commons.documents.enable = true;
    users.users.alice = {
      isNormalUser = true;
      extraGroups = [ "commons-documents" ];
    };
    users.users.bob.isNormalUser = true;
    system.stateVersion = "26.05";
  };
  testScript = ''
    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.fail("systemctl is-active commons-documents")
    machine.fail("su -s /bin/sh bob -c 'documentsctl list'")
    machine.succeed("systemctl stop commons-documents")
    machine.succeed("su -s /bin/sh alice -c 'documentsctl list'")
    machine.wait_for_unit("commons-documents.service")
    machine.succeed("printf 'hello' | su -s /bin/sh alice -c 'documentsctl create hello.txt'")
    assert machine.succeed("su -s /bin/sh alice -c 'documentsctl read hello.txt'") == "hello"
    machine.fail("su -s /bin/sh bob -c 'documentsctl read hello.txt'")
    machine.fail("su -s /bin/sh alice -c 'cat /var/lib/commons-documents/hello.txt'")
    machine.succeed("test $(stat -c %U:%a /var/lib/commons-documents) = commons-documents:700")
    machine.succeed("test $(stat -c %U:%a /var/lib/commons-documents/hello.txt) = commons-documents:600")
    machine.succeed("systemctl stop commons-documents")
    assert machine.succeed("su -s /bin/sh alice -c 'documentsctl read hello.txt'") == "hello"
    machine.shutdown()
    machine.start()
    machine.wait_for_unit("multi-user.target")
    assert machine.succeed("su -s /bin/sh alice -c 'documentsctl read hello.txt'") == "hello"
  '';
}
