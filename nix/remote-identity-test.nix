let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
  tests = import ./remote-test-package.nix { inherit pkgs; };
in pkgs.testers.runNixOSTest {
  name = "commons-remote-identity";
  nodes.machine = { ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration.enable = true;
    users.users.alice = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
    environment.systemPackages = [ tests pkgs.python3 ];
    system.stateVersion = "26.05";
  };
  testScript = ''
    import json
    import shlex
    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("postgresql.service")
    machine.succeed("su -s /bin/sh postgres -c 'createdb -O commons-collaboration commons-remote-tests'")
    command = "COMMONS_TEST_DATABASE='host=/run/postgresql user=commons-collaboration dbname=commons-remote-tests' commons-remote-tests --ignored --exact remote_tests::remote_identity_postgres --nocapture"
    machine.succeed("su -s /bin/sh commons-collaboration -c " + shlex.quote(command), timeout=120)
    machine.succeed("commonsctl bind-user alice")
    for command in ["issue-invite", "invite-status 00000000-0000-0000-0000-000000000001", "revoke-invite 00000000-0000-0000-0000-000000000001", "revoke-session 00000000-0000-0000-0000-000000000001"]:
        status, output = machine.execute("su -s /bin/sh alice -c " + shlex.quote("commonsctl " + command) + " 2>&1")
        assert status != 0 and "AccessDenied" in output, output
    # Keep issued bearer credentials out of the driver's command/output log.
    machine.succeed("umask 077; commonsctl issue-invite > /tmp/invite.json")
    machine.succeed("python3 -c 'import json; d=json.load(open(\"/tmp/invite.json\")); open(\"/tmp/invite-id\",\"w\").write(d[\"id\"])'")
    invite_id = machine.succeed("cat /tmp/invite-id").strip()
    status = json.loads(machine.succeed("commonsctl invite-status " + invite_id))
    assert status["consumed_principal"] == "" and not status["revoked"]
    machine.succeed("commonsctl revoke-invite " + invite_id)
    assert json.loads(machine.succeed("commonsctl invite-status " + invite_id))["revoked"]
  '';
}
