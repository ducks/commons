# Included by the real multi-user NixOS test after identity checks.
def command(user, *args):
    if args[0] in ("spaces", "conversations") and "--limit" not in args:
        args = (*args, "--limit", "2")
    return run_as(user, "commonsctl " + shlex.join(args))


def call(user, *args):
    output = machine.succeed(command(user, *args))
    return json.loads(output) if output.strip() else None


def rejected(user, error, *args):
    status, output = machine.execute(command(user, *args) + " 2>&1")
    assert status != 0 and error in output, output
    return output


carol = json.loads(machine.succeed("commonsctl bind-user carol"))
space = call("alice", "create-space", "Private space")
other = call("alice", "create-space", "Other space")
channel = call("alice", "create-channel", "Private channel")
assert channel["id"] == channel["scope_id"]
assert call("bob", "spaces")["items"] == []
assert call("bob", "conversations")["items"] == []

hidden = rejected("bob", "AccessDenied", "space", space["id"])
missing = rejected("bob", "AccessDenied", "space", "00000000-0000-0000-0000-000000000099")
assert hidden == missing
assert "Private" not in hidden
rejected("bob", "AccessDenied", "conversation", channel["id"])
rejected("bob", "AccessDenied", "create-topic", space["id"], "Unauthorized")
rejected("bob", "AccessDenied", "conversations", "--space", space["id"])
rejected("alice", "InvalidInput", "create-space", " ")
rejected("alice", "InvalidInput", "create-channel", "x" * 201)
rejected("alice", "InvalidInput", "spaces", "--limit", "0")
rejected("alice", "InvalidInput", "conversations", "--limit", "101")
rejected("alice", "InvalidInput", "conversations", "--limit", "3")
rejected("alice", "InvalidInput", "conversations", "--kind", "invalid")

call("alice", "set-member", space["id"], bob["principal_id"], "member")
call("alice", "set-member", other["id"], bob["principal_id"], "member")
topic = call("bob", "create-topic", space["id"], "First topic")
topic2 = call("alice", "create-topic", space["id"], "Second topic")
assert topic["kind"] == "topic" and topic["scope_id"] == space["id"]
assert call("bob", "conversation", topic["id"])["role"] == "member"
rejected("bob", "AccessDenied", "set-member", space["id"], carol["principal_id"], "member")
# Topics have no independent scope or membership override.
rejected("alice", "AccessDenied", "set-member", topic["id"], carol["principal_id"], "member")
rejected("alice", "AccessDenied", "create-topic", channel["id"], "Wrong scope")
call("alice", "set-member", space["id"], bob["principal_id"], "moderator")
call("bob", "set-member", space["id"], carol["principal_id"], "member")
assert call("carol", "conversation", topic["id"])["role"] == "member"
rejected("bob", "AccessDenied", "set-member", space["id"], carol["principal_id"], "moderator")
rejected("bob", "AccessDenied", "set-member", space["id"], alice["principal_id"], "none")
rejected("bob", "AccessDenied", "set-member", space["id"], bob["principal_id"], "member")
rejected("alice", "AccessDenied", "set-member", space["id"], alice["principal_id"], "none")
call("bob", "set-member", space["id"], carol["principal_id"], "none")
rejected("carol", "AccessDenied", "conversation", topic["id"])
rejected("carol", "AccessDenied", "conversation", topic2["id"])
assert call("carol", "conversations")["items"] == []
rejected("bob", "AccessDenied", "conversation", channel["id"])
call("alice", "set-member", channel["id"], bob["principal_id"], "member")
assert call("bob", "conversation", channel["id"])["role"] == "member"

page = call("bob", "spaces", "--limit", "1")
assert len(page["items"]) == 1 and page["next_cursor"]
next_page = call("bob", "spaces", "--limit", "1", "--cursor", page["next_cursor"])
assert len(next_page["items"]) == 1 and not next_page["next_cursor"]
assert page["items"][0]["id"] != next_page["items"][0]["id"]
rejected("alice", "InvalidCursor", "spaces", "--limit", "1", "--cursor", page["next_cursor"])
rejected("bob", "InvalidCursor", "spaces", "--limit", "2", "--cursor", page["next_cursor"])
rejected("bob", "InvalidCursor", "conversations", "--limit", "1", "--cursor", page["next_cursor"])
rejected("bob", "InvalidCursor", "spaces", "--limit", "1", "--cursor", page["next_cursor"] + "0")
topics = call("bob", "conversations", "--kind", "topic", "--space", space["id"], "--limit", "1")
assert len(topics["items"]) == 1 and topics["next_cursor"]
rejected("bob", "InvalidCursor", "conversations", "--kind", "topic", "--space", other["id"], "--limit", "1", "--cursor", topics["next_cursor"])

# Same D-Bus connection must lose both read and write access after revocation.
machine.succeed("install -d -m 777 /tmp/conversation-probe")
probe = run_as("bob", "python3 /etc/conversation-probe.py " + topic["id"] + " " + space["id"])
machine.succeed("(" + probe + " > /tmp/probe.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/conversation-probe/ready")
call("alice", "set-member", space["id"], bob["principal_id"], "none")
machine.succeed("touch /tmp/conversation-probe/revoked")
machine.wait_until_succeeds("test -e /tmp/conversation-probe/passed")
rejected("bob", "AccessDenied", "conversations", "--kind", "topic", "--space", space["id"], "--limit", "1", "--cursor", topics["next_cursor"])
assert all(item["scope_id"] != space["id"] for item in call("bob", "conversations")["items"])

# Revoke the next visible space between pages; the old cursor grants no access.
page = call("alice", "spaces", "--limit", "1")
bob_page = call("bob", "spaces", "--limit", "1")
call("alice", "set-member", space["id"], bob["principal_id"], "member")
bob_page = call("bob", "spaces", "--limit", "1")
remaining = other if bob_page["items"][0]["id"] == space["id"] else space
call("alice", "set-member", remaining["id"], bob["principal_id"], "none")
assert call("bob", "spaces", "--limit", "1", "--cursor", bob_page["next_cursor"])["items"] == []
call("alice", "set-member", space["id"], bob["principal_id"], "member")

# Force a writer to wait for a scope lock, then commit revocation. Its access
# check must use a fresh statement snapshot after acquiring that lock.
script = (
    "BEGIN;\nSELECT id FROM access_scopes WHERE id='" + space["id"] + "' FOR UPDATE;\n"
    "\\! touch /tmp/revocation-locked\n"
    "\\! timeout 120 sh -c 'until test -e /tmp/release-revocation; do sleep 0.1; done'\n"
    "DELETE FROM memberships WHERE scope_id='" + space["id"] + "' AND principal_id='" + bob["principal_id"] + "';\nCOMMIT;\n"
)
machine.succeed("printf %s " + shlex.quote(script) + " > /tmp/revoke.sql")
machine.succeed("(" + run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /tmp/revoke.sql") + " > /tmp/revoke.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/revocation-locked")
writer = command("bob", "create-topic", space["id"], "blocked-write")
machine.succeed("(test_exit=0; " + writer + " > /tmp/writer.log 2>&1 || test_exit=$?; echo $test_exit > /tmp/writer.exit) > /tmp/writer-shell.log 2>&1 &")
wait_sql = "SELECT count(*) FROM pg_stat_activity WHERE datname='commons-collaboration' AND wait_event_type='Lock'"
machine.wait_until_succeeds(run_as("commons-collaboration", "psql -d commons-collaboration -At -c " + shlex.quote(wait_sql)) + " | grep -qx 1")
reader = command("bob", "conversation", topic["id"])
machine.succeed("(test_exit=0; " + reader + " > /tmp/reader.log 2>&1 || test_exit=$?; echo $test_exit > /tmp/reader.exit) > /tmp/reader-shell.log 2>&1 &")
machine.succeed("touch /tmp/release-revocation")
machine.wait_until_succeeds("test -e /tmp/writer.exit")
assert machine.succeed("cat /tmp/writer.exit").strip() != "0"
machine.succeed("grep AccessDenied /tmp/writer.log")
machine.wait_until_succeeds("test -e /tmp/reader.exit")
assert machine.succeed("cat /tmp/reader.exit").strip() != "0"
machine.succeed("grep AccessDenied /tmp/reader.log")
assert sql("SELECT count(*) FROM conversations WHERE title='blocked-write'") == "0"
call("alice", "set-member", space["id"], bob["principal_id"], "member")
machine.succeed("systemctl restart commons-collaboration")
rejected("alice", "InvalidCursor", "spaces", "--limit", "1", "--cursor", page["next_cursor"])
assert call("bob", "conversation", topic["id"])["scope_id"] == space["id"]
