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
    # Use the service database so the CLI can inspect identities enrolled by the real API.
    command = "COMMONS_TEST_DATABASE='host=/run/postgresql user=commons-collaboration dbname=commons-collaboration' commons-remote-tests --ignored --exact remote_tests::account_inventory_postgres --nocapture"
    machine.succeed("su -s /bin/sh commons-collaboration -c " + shlex.quote(command), timeout=120)
    machine.succeed("commonsctl bind-user alice")
    for command in ["remote-members", "device-sessions 00000000-0000-0000-0000-000000000001", "issue-invite", "invite-status 00000000-0000-0000-0000-000000000001", "revoke-invite 00000000-0000-0000-0000-000000000001", "revoke-session 00000000-0000-0000-0000-000000000001"]:
        status, output = machine.execute("su -s /bin/sh alice -c " + shlex.quote("commonsctl " + command) + " 2>&1")
        assert status != 0 and "AccessDenied" in output, output
    first = json.loads(machine.succeed("commonsctl remote-members --limit 1"))
    last = json.loads(machine.succeed("commonsctl remote-members --limit 1 --after " + first["next_after"]))
    assert len(first["items"]) == len(last["items"]) == 1 and not last["next_after"]
    members = first["items"] + last["items"]
    assert sorted(member["enabled"] for member in members) == [False, True]
    for member in members:
        sessions = json.loads(machine.succeed("commonsctl device-sessions " + member["principal_id"]))
        assert sessions["items"] and all("secret" not in key for item in sessions["items"] for key in item)
        if not member["enabled"]:
            assert all(not item["active"] for item in sessions["items"])
    machine.fail("commonsctl remote-members --limit 0")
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
