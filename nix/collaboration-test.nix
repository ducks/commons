let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
in pkgs.testers.runNixOSTest {
  name = "commons-identities";
  nodes.machine = { ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration.enable = true;
    users.users = {
      alice = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
      bob = { isNormalUser = true; uid = 1101; extraGroups = [ "commons-members" ]; };
      carol = { isNormalUser = true; uid = 1102; extraGroups = [ "commons-members" ]; };
      outsider = { isNormalUser = true; uid = 1103; };
    };
    environment.systemPackages = [ pkgs.dbus ];
    system.stateVersion = "26.05";
  };
  testScript = ''
    import json
    import shlex

    def run_as(user, command):
        return "su -s /bin/sh " + user + " -c " + shlex.quote(command)

    def sql(statement):
        command = "psql -d commons-collaboration -At -v ON_ERROR_STOP=1 -c " + shlex.quote(statement)
        return machine.succeed(run_as("commons-collaboration", command)).strip()

    def denied(command):
        code, output = machine.execute(command + " 2>&1")
        assert code != 0 and "AccessDenied" in output, output

    machine.start()
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("postgresql.service")
    machine.fail("systemctl is-active commons-collaboration")
    # A migration failure must roll back all partially created schema objects.
    sql("CREATE TABLE identity_reservations (conflict BOOLEAN)")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT count(*) FROM information_schema.tables WHERE table_schema='public' AND table_name IN ('principals','commons_schema')") == "0"
    sql("DROP TABLE identity_reservations")
    machine.succeed("systemctl reset-failed")
    machine.succeed("commonsctl ready")
    machine.wait_for_unit("commons-collaboration.service")
    assert sql("SELECT version FROM commons_schema") == "1"
    denied(run_as("alice", "commonsctl whoami"))
    denied(run_as("outsider", "commonsctl whoami"))

    alice = json.loads(machine.succeed("commonsctl bind-user alice"))
    bob = json.loads(machine.succeed("commonsctl bind-user bob"))
    assert alice["principal_id"] != bob["principal_id"]
    assert alice["uid"] == 1100 and bob["uid"] == 1101
    assert json.loads(machine.succeed("commonsctl bind-user alice")) == alice
    assert json.loads(machine.succeed(run_as("alice", "commonsctl whoami"))) == alice
    assert json.loads(machine.succeed(run_as("bob", "commonsctl whoami"))) == bob
    denied(run_as("carol", "commonsctl whoami"))
    denied(run_as("alice", "commonsctl bind-user carol"))
    denied(run_as("alice", "commonsctl disable-user " + bob["principal_id"]))
    denied(run_as("alice", "commonsctl rebind-user " + bob["principal_id"] + " carol 1101"))
    machine.fail("commonsctl bind-user outsider")

    # GetCurrentUser has no request UID/author argument.
    machine.fail(run_as("alice", "dbus-send --system --print-reply --dest=org.commons.Collaboration /org/commons/Collaboration org.commons.Collaboration1.GetCurrentUser uint32:1101"))
    machine.fail(run_as("alice", "psql -d commons-collaboration -c 'SELECT * FROM principals'"))
    assert machine.succeed("systemctl show commons-collaboration -p User --value").strip() == "commons-collaboration"

    machine.succeed("commonsctl disable-user " + alice["principal_id"])
    denied(run_as("alice", "commonsctl whoami"))
    machine.fail("commonsctl bind-user alice")
    machine.fail("commonsctl rebind-user " + alice["principal_id"] + " alice 9999")
    assert json.loads(machine.succeed("commonsctl rebind-user " + alice["principal_id"] + " alice 1100")) == alice
    machine.fail("commonsctl rebind-user " + alice["principal_id"] + " carol 1100")

    # Changed account name at the same UID is not silently accepted.
    machine.succeed("usermod -l renamed alice")
    denied(run_as("renamed", "commonsctl whoami"))
    machine.fail("commonsctl bind-user renamed")
    machine.succeed("commonsctl disable-user " + alice["principal_id"])
    renamed = json.loads(machine.succeed("commonsctl rebind-user " + alice["principal_id"] + " renamed 1100"))
    assert renamed["principal_id"] == alice["principal_id"]
    assert json.loads(machine.succeed(run_as("renamed", "commonsctl whoami"))) == renamed

    # The old account name remains reserved, even under a different UID.
    machine.succeed("useradd -u 1104 -G commons-members alice")
    machine.fail("commonsctl bind-user alice")
    machine.succeed("userdel alice")
    machine.succeed("usermod -l alice renamed")
    machine.succeed("commonsctl disable-user " + alice["principal_id"])
    machine.succeed("commonsctl rebind-user " + alice["principal_id"] + " alice 1100")

    machine.succeed("gpasswd -d bob commons-members")
    denied(run_as("bob", "commonsctl whoami"))
    machine.succeed("usermod -a -G commons-members bob")
    machine.succeed("systemctl restart commons-collaboration")
    assert json.loads(machine.succeed(run_as("alice", "commonsctl whoami"))) == alice
    assert sql("SELECT count(*) FROM principals") == "2"
    # Losing PostgreSQL must not leave a permanently broken active daemon.
    sql("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname='commons-collaboration' AND pid<>pg_backend_pid()")
    machine.wait_until_succeeds("commonsctl ready")

    # Transactional migration is repeatable; newer and older schemas are rejected.
    machine.succeed("systemctl stop commons-collaboration")
    sql("UPDATE commons_schema SET version=999")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("journalctl -u commons-collaboration --no-pager | grep 'unsupported collaboration database schema'")
    machine.succeed("systemctl stop commons-collaboration")
    sql("UPDATE commons_schema SET version=0")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    sql("UPDATE commons_schema SET version=1")
    machine.succeed("systemctl reset-failed")
    machine.succeed("systemctl start commons-collaboration")
    assert json.loads(machine.succeed(run_as("bob", "commonsctl whoami"))) == bob

    machine.shutdown()
    machine.start()
    machine.wait_for_unit("multi-user.target")
    assert json.loads(machine.succeed(run_as("alice", "commonsctl whoami"))) == alice
    assert json.loads(machine.succeed(run_as("bob", "commonsctl whoami"))) == bob
  '';
}
