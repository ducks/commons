let
  pkgs = import (builtins.fetchTarball {
    url = "https://github.com/NixOS/nixpkgs/archive/da6dc0e7b26060f2f71ce3ef7088fb56ee44fa36.tar.gz";
    sha256 = "sha256-MlvRfa1O5Cqc2/a+gG+l9TSuowEoCKCmrJ1d9oAVm0I=";
  }) {};
in pkgs.testers.runNixOSTest {
  name = "commons-remote-local-regression";
  nodes.machine = { ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration.enable = true;
    services.commons.collaboration.maxPageSize = 2;
    services.commons.collaboration.maxMessageBytes = 128;
    services.commons.collaboration.maxEventBatch = 2;
    services.commons.collaboration.retainedEvents = 8;
    services.commons.collaboration.wakeupIntervalSeconds = 1;
    services.commons.collaboration.maxMentions = 2;
    services.commons.collaboration.maxSummaryCount = 2;
    services.commons.collaboration.maxActivityEntries = 2;
    services.commons.collaboration.presenceTtlSeconds = 4;
    services.commons.collaboration.typingTtlSeconds = 1;
    users.users = {
      alice = { isNormalUser = true; uid = 1100; extraGroups = [ "commons-members" ]; };
      bob = { isNormalUser = true; uid = 1101; extraGroups = [ "commons-members" ]; };
      carol = { isNormalUser = true; uid = 1102; extraGroups = [ "commons-members" ]; };
      helper = { isSystemUser = true; uid = 1110; group = "commons-members"; };
      outsider = { isNormalUser = true; uid = 1103; };
    };
    environment.systemPackages = [ pkgs.dbus (pkgs.python3.withPackages (ps: [ ps.dbus-python ])) ];
    environment.etc."conversation-probe.py".source = ../tests/conversation-probe.py;
    environment.etc."settings-probe.py".source = ../tests/settings-probe.py;
    environment.etc."chat-probe.py".source = ../tests/chat-probe.py;
    environment.etc."commons-008.sql".source = ../applications/collaboration/migrations/008-node.sql;
    environment.etc."commons-007.sql".source = ../applications/collaboration/migrations/007-settings.sql;
    environment.etc."commons-006.sql".source = ../applications/collaboration/migrations/006-forum.sql;
    environment.etc."commons-005.sql".source = ../applications/collaboration/migrations/005-chat.sql;
    environment.etc."commons-004.sql".source = ../applications/collaboration/migrations/004-delivery.sql;
    environment.etc."commons-003.sql".source = ../applications/collaboration/migrations/003-messages.sql;
    environment.etc."commons-002.sql".source = ../applications/collaboration/migrations/002-conversations.sql;
    environment.etc."commons-001.sql".source = ../applications/collaboration/migrations/001-identities.sql;
    system.stateVersion = "26.05";
  };
  nodes.fresh = { ... }: {
    imports = [ ./modules/collaboration.nix ];
    services.commons.collaboration.enable = true;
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
    # Upgrade a real v1 schema, including a preserved retired identity.
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-001.sql"))
    sql("CREATE TABLE commons_schema (singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK(singleton), version INTEGER NOT NULL); INSERT INTO commons_schema(version) VALUES(1)")
    sql("INSERT INTO principals(id,kind,account,linux_uid,enabled) VALUES('00000000-0000-0000-0000-000000000001','human','retired',1199,FALSE)")
    sql("CREATE TABLE access_scopes (conflict BOOLEAN)")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "1"
    assert sql("SELECT count(*) FROM information_schema.tables WHERE table_schema='public' AND table_name='memberships'") == "0"
    sql("DROP TABLE access_scopes")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-002.sql"))
    sql("UPDATE commons_schema SET version=2; CREATE TABLE messages(conflict BOOLEAN)")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "2"
    assert sql("SELECT count(*) FROM principals WHERE kind='system'") == "0"
    assert sql("SELECT count(*) FROM information_schema.columns WHERE table_name='conversations' AND column_name='next_position'") == "0"
    sql("DROP TABLE messages")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-003.sql"))
    sql("UPDATE commons_schema SET version=3; CREATE TABLE delivery_events(conflict BOOLEAN)")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "3"
    assert sql("SELECT count(*) FROM information_schema.tables WHERE table_name='delivery_config'") == "0"
    sql("DROP TABLE delivery_events")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-004.sql"))
    sql("INSERT INTO delivery_config(cursor_key,retention) VALUES(decode(repeat('ab',32),'hex'),8); UPDATE commons_schema SET version=4; CREATE INDEX messages_unread ON messages(id)")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "4"
    assert sql("SELECT count(*) FROM information_schema.tables WHERE table_name='message_mentions'") == "0"
    sql("DROP INDEX messages_unread")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-005.sql"))
    sql("UPDATE commons_schema SET version=5; ALTER TABLE conversations ADD COLUMN topic_revision BOOLEAN")
    sql("INSERT INTO access_scopes VALUES('00000000-0000-0000-0000-000000000010','space','Legacy space'); INSERT INTO conversations(id,kind,scope_id,scope_kind,title,next_position) VALUES('00000000-0000-0000-0000-000000000011','topic','00000000-0000-0000-0000-000000000010','space','Legacy topic',2)")
    sql("INSERT INTO messages(id,conversation_id,author_id,position,kind,payload_version,payload) VALUES('00000000-0000-0000-0000-000000000012','00000000-0000-0000-0000-000000000011','00000000-0000-0000-0000-000000000001',1,'user',1,jsonb_build_object('text','retained opening')); INSERT INTO message_revisions SELECT id,revision,payload,hidden,updated_at_ms FROM messages")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "5"
    assert sql("SELECT count(*) FROM information_schema.columns WHERE table_name='conversations' AND column_name='closed'") == "0"
    sql("ALTER TABLE conversations DROP COLUMN topic_revision")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-006.sql"))
    sql("UPDATE commons_schema SET version=6; ALTER TABLE delivery_events ADD CONSTRAINT personal_event_shape CHECK(TRUE)")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "6"
    assert sql("SELECT count(*) FROM information_schema.tables WHERE table_name='user_settings'") == "0"
    assert sql("SELECT is_nullable FROM information_schema.columns WHERE table_name='delivery_events' AND column_name='scope_id'") == "NO"
    sql("ALTER TABLE delivery_events DROP CONSTRAINT personal_event_shape")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-007.sql"))
    sql("UPDATE commons_schema SET version=7; CREATE TABLE node_identity(conflict BOOLEAN)")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "7"
    sql("DROP TABLE node_identity")
    machine.succeed(run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /etc/commons-008.sql"))
    import uuid
    migrated_node = str(uuid.uuid4())
    migrated_community = str(uuid.uuid4())
    sql("INSERT INTO node_identity(node_id,community_id) VALUES('" + migrated_node + "','" + migrated_community + "')")
    sql("UPDATE commons_schema SET version=8; CREATE TABLE remote_sessions(conflict BOOLEAN)")
    machine.succeed("systemctl reset-failed")
    machine.fail("systemctl start commons-collaboration")
    machine.succeed("systemctl stop commons-collaboration")
    assert sql("SELECT version FROM commons_schema") == "8"
    assert sql("SELECT count(*) FROM information_schema.columns WHERE table_name='principals' AND column_name='identity_mode'") == "0"
    assert sql("SELECT count(*) FROM information_schema.tables WHERE table_name='remote_invites'") == "0"
    sql("DROP TABLE remote_sessions")
    machine.succeed("systemctl reset-failed")
    machine.succeed("commonsctl ready")
    machine.wait_for_unit("commons-collaboration.service")
    assert sql("SELECT version FROM commons_schema") == "9"
    assert sql("SELECT closed,topic_revision,next_position FROM conversations WHERE id='00000000-0000-0000-0000-000000000011'") == "f|1|2"
    assert sql("SELECT payload->>'text' FROM messages WHERE id='00000000-0000-0000-0000-000000000012'") == "retained opening"
    assert sql("SELECT account FROM principals WHERE linux_uid=1199") == "retired"
    identity = json.loads(machine.succeed("commonsctl node-identity"))
    import uuid
    assert set(identity) == {"node_id", "community_id"}
    assert uuid.UUID(identity["node_id"]).version == 4
    assert uuid.UUID(identity["community_id"]).version == 4
    assert identity == {"node_id": migrated_node, "community_id": migrated_community}
    fresh.start()
    fresh.wait_for_unit("multi-user.target")
    fresh.wait_for_unit("postgresql.service")
    fresh_identity = json.loads(fresh.succeed("commonsctl node-identity"))
    assert set(fresh_identity.values()).isdisjoint(identity.values())
    fresh.succeed("systemctl restart commons-collaboration")
    assert json.loads(fresh.succeed("commonsctl node-identity")) == fresh_identity
    fresh.shutdown()
    denied(run_as("alice", "commonsctl node-identity"))
    denied(run_as("outsider", "commonsctl node-identity"))
    denied(run_as("alice", "commonsctl whoami"))
    denied(run_as("outsider", "commonsctl whoami"))

    alice = json.loads(machine.succeed("commonsctl bind-user alice"))
    bob = json.loads(machine.succeed("commonsctl bind-user bob"))
    assert json.loads(machine.succeed(run_as("alice", "commonsctl node-identity"))) == identity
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
    assert json.loads(machine.succeed("commonsctl node-identity")) == identity
    assert json.loads(machine.succeed(run_as("alice", "commonsctl whoami"))) == alice
    assert sql("SELECT count(*) FROM principals") == "4"
    # Lost identity fails closed instead of silently becoming another node.
    machine.succeed("systemctl stop commons-collaboration")
    sql("DELETE FROM node_identity")
    machine.fail("systemctl start commons-collaboration")
    assert sql("SELECT count(*) FROM node_identity") == "0"
    machine.succeed("systemctl stop commons-collaboration")
    sql("INSERT INTO node_identity(node_id,community_id) VALUES ('" + identity["node_id"] + "','" + identity["community_id"] + "')")
    machine.succeed("systemctl reset-failed")
    machine.succeed("systemctl start commons-collaboration")
    assert json.loads(machine.succeed("commonsctl node-identity")) == identity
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
    sql("UPDATE commons_schema SET version=9")
    machine.succeed("systemctl reset-failed")
    machine.succeed("systemctl start commons-collaboration")
    assert json.loads(machine.succeed(run_as("bob", "commonsctl whoami"))) == bob

    ${builtins.readFile ../tests/conversations.py}
    ${builtins.readFile ../tests/messages.py}
    ${builtins.readFile ../tests/delivery.py}
    ${builtins.readFile ../tests/chat.py}
    ${builtins.readFile ../tests/forum.py}
    ${builtins.readFile ../tests/settings.py}

    machine.shutdown()
    machine.start()
    machine.wait_for_unit("multi-user.target")
    assert json.loads(machine.succeed(run_as("alice", "commonsctl whoami"))) == alice
    assert json.loads(machine.succeed(run_as("bob", "commonsctl whoami"))) == bob
    assert call("bob", "conversation", topic["id"])["scope_id"] == space["id"]
    rejected("carol", "AccessDenied", "conversation", topic["id"])
    assert call("bob", "message", persisted["base"]["id"]) == persisted
    assert send("alice", topic2["id"], "persisted", persist_key) == persisted
    assert call("alice", "message", editing)["base"]["hidden"]
    assert changes("bob", crash_cursor)["items"] == []
    assert call("bob", "message", crash_message["base"]["id"]) == crash_message
    assert call("bob", "read-position", topic["id"]) == read_persisted
    assert summary("bob", cid) == chat_summary_persisted
    assert call("bob", "mentions", chat_persisted["base"]["id"]) == [bob["principal_id"]]
    assert activity("alice", cid)["items"] == []
    assert call("bob", "settings") == settings_persisted
    assert call("bob", "conversation-preferences", settings_cid) == settings_mute_persisted
    assert call("bob", "should-notify", settings_mention["base"]["id"])["reason"] == "muted"
    assert call("bob", "topic", ftid) == forum_persisted_bob
    assert open_forum("bob", fsid, "First forum topic", "Opening body", forum_key)["opening"]["base"]["hidden"]
    rejected("bob", "TopicClosed", "send", ftid, "still closed after reboot", "--request-key", key())
  '';
}
