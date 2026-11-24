# Included after message tests, with a two-entry batch and eight-event retention.
import time
def begin(user):
    return call(user, "begin-sync")


def changes(user, cursor, limit=2):
    return call(user, "changes", cursor, "--limit", str(limit))


def drain(user, cursor):
    items = []
    for _ in range(20):
        page = changes(user, cursor)
        assert len(page["items"]) <= 2
        items.extend(page["items"])
        cursor = page["cursor"]
        if not page["has_more"]:
            return items, cursor
    raise AssertionError("catch-up did not terminate")


cursor = begin("bob")
carol_cursor = begin("carol")
rejected("outsider", "AccessDenied", "begin-sync")
rejected("carol", "InvalidCursor", "changes", cursor, "--limit", "2")
rejected("bob", "InvalidCursor", "changes", cursor + "0", "--limit", "2")
rejected("bob", "ResyncRequired", "changes", "", "--limit", "2")
rejected("bob", "InvalidInput", "changes", cursor, "--limit", "3")
rejected("bob", "InvalidInput", "changes", cursor, "--limit", "0")

request_key = key()
new = send("alice", topic["id"], "durable-private-body", request_key)
mid = new["base"]["id"]
page = changes("bob", cursor)
assert len(page["items"]) == 1 and page["items"][0]["message_id"] == mid
assert page["items"][0]["kind"] == "message_changed"
assert "durable-private-body" not in json.dumps(page)
assert changes("carol", carol_cursor)["items"] == []
assert changes("carol", carol_cursor)["cursor"] == carol_cursor
assert changes("bob", cursor) == page  # Repeated delivery is intentionally safe.
assert send("alice", topic["id"], "durable-private-body", request_key) == new
assert changes("bob", page["cursor"])["items"] == []
call("alice", "edit", mid, "1", "edited-private-body")
call("alice", "hide", mid, "2")
events, cursor = drain("bob", page["cursor"])
assert len(events) == 3  # Edit, tombstone, system event.
assert "edited-private-body" not in json.dumps(events)
# Consumer reconciliation uses IDs/current revisions, not append-per-notification.
cache = {}
for event in events + events:
    if event["kind"] == "message_changed":
        message = call("bob", "message", event["message_id"])
        cache[message["base"]["id"]] = message
assert len(cache) == 2 and cache[mid]["base"]["hidden"] and not cache[mid]["payload_json"]

# Read state is scoped to the authenticated principal and monotonic.
alice_cursor, bob_cursor = begin("alice"), begin("bob")
assert call("bob", "read-position", topic["id"])["position"] == 0
position = new["base"]["position"]
assert call("bob", "mark-read", topic["id"], str(position))["position"] == position
assert call("bob", "mark-read", topic["id"], "0")["position"] == position
assert call("alice", "read-position", topic["id"])["position"] == 0
read_events, bob_cursor = drain("bob", bob_cursor)
assert len(read_events) == 1 and read_events[0]["kind"] == "read_changed"
assert changes("alice", alice_cursor)["items"] == []
rejected("bob", "InvalidInput", "mark-read", topic["id"], "18446744073709551615")
rejected("bob", "InvalidInput", "mark-read", topic["id"], str(position + 100))
rejected("carol", "AccessDenied", "read-position", topic["id"])
rejected("carol", "AccessDenied", "mark-read", topic["id"], "0")
results = parallel("read-progress", [command("bob", "mark-read", topic["id"], str(value)) for value in (0,position+1,position)])
assert all(code == 0 for code, _ in results), results
assert call("bob", "read-position", topic["id"])["position"] == position+1

# Membership changes clear the whole known scope, not newly private content.
bob_cursor = begin("bob")
unread = send("alice", topic["id"], "not-for-revoked-reader")
call("alice", "set-member", space["id"], bob["principal_id"], "none")
send("alice", topic["id"], "after-revocation")
events, bob_cursor = drain("bob", bob_cursor)
assert [event["kind"] for event in events] == ["access_lost"]
assert events[0]["scope_id"] == space["id"]
assert events[0]["conversation_id"] == events[0]["message_id"] == ""
rejected("bob", "AccessDenied", "message", unread["base"]["id"])
rejected("bob", "AccessDenied", "mark-read", topic["id"], "0")
call("alice", "set-member", space["id"], bob["principal_id"], "none")
assert changes("bob", bob_cursor)["items"] == []
call("alice", "set-member", space["id"], bob["principal_id"], "member")
regained, bob_cursor = drain("bob", bob_cursor)
assert len(regained) == 1 and regained[0]["kind"] == "scope_changed"
assert call("bob", "read-position", topic["id"])["position"] == position+1

# Creating a topic is discoverable, and grants signal a scoped rebuild.
bob_cursor = begin("bob")
new_topic = call("alice", "create-topic", space["id"], "Catch-up topic")
events, bob_cursor = drain("bob", bob_cursor)
assert events[0]["kind"] == "conversation_changed" and events[0]["conversation_id"] == new_topic["id"]
carol_cursor = begin("carol")
call("alice", "set-member", space["id"], carol["principal_id"], "member")
assert changes("carol", carol_cursor)["items"][0]["kind"] == "scope_changed"
call("alice", "set-member", space["id"], carol["principal_id"], "none")

# If recording fails, message/position/idempotency state rolls back too.
head = sql("SELECT next_position FROM conversations WHERE id='" + new_topic["id"] + "'")
failed_key = key()
sql("ALTER TABLE delivery_events ADD CONSTRAINT reject_messages CHECK(message_id='') NOT VALID")
rejected("alice", "Unavailable", "send", new_topic["id"], "must roll back", "--request-key", failed_key)
assert sql("SELECT next_position FROM conversations WHERE id='" + new_topic["id"] + "'") == head
assert sql("SELECT count(*) FROM message_requests WHERE request_key='" + failed_key + "'") == "0"
sql("ALTER TABLE delivery_events DROP CONSTRAINT reject_messages")
assert send("alice", new_topic["id"], "must roll back", failed_key)["base"]["position"] == int(head)

# Bounded retention explicitly rejects old cursors. Changing batch size is valid.
old_cursor = begin("bob")
for i in range(9):
    send("alice", new_topic["id"], "retention " + str(i))
rejected("bob", "ResyncRequired", "changes", old_cursor, "--limit", "2")
assert int(sql("SELECT count(*) FROM delivery_events WHERE principal_id='" + bob["principal_id"] + "'")) == 8
bob_cursor = begin("bob")  # Record first, clear/rebuild authorized views, then catch up.
send("alice", new_topic["id"], "during resync")
assert len(changes("bob", bob_cursor, 1)["items"]) == 1
assert len(changes("bob", bob_cursor, 2)["items"]) == 1

# Force catch-up to wait on a scope lock, then revoke before its access check.
bob_cursor = begin("bob")
waiting = send("alice", new_topic["id"], "blocked event")
script = (
    "BEGIN;\nSELECT id FROM access_scopes WHERE id='" + space["id"] + "' FOR UPDATE;\n"
    "\\! touch /tmp/delivery-locked\n"
    "\\! timeout 120 sh -c 'until test -e /tmp/release-delivery; do sleep 0.1; done'\n"
    "DELETE FROM memberships WHERE scope_id='" + space["id"] + "' AND principal_id='" + bob["principal_id"] + "';\n"
    "SELECT commons_emit('" + space["id"] + "','','','access_lost','" + bob["principal_id"] + "');\nCOMMIT;\n"
)
machine.succeed("printf %s " + shlex.quote(script) + " > /tmp/delivery-revoke.sql")
machine.succeed("(" + run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /tmp/delivery-revoke.sql") + " > /tmp/delivery-revoke.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/delivery-locked")
reader = command("bob", "changes", bob_cursor, "--limit", "2")
machine.succeed("(test_exit=0; " + reader + " > /tmp/delivery-reader.out 2>&1 || test_exit=$?; echo $test_exit > /tmp/delivery-reader.exit) > /tmp/delivery-reader.shell 2>&1 &")
machine.wait_until_succeeds(run_as("commons-collaboration", "psql -d commons-collaboration -At -c " + shlex.quote(wait_sql)) + " | grep -qx 1")
machine.succeed("touch /tmp/release-delivery")
machine.wait_until_succeeds("test -e /tmp/delivery-reader.exit")
assert machine.succeed("cat /tmp/delivery-reader.exit").strip() == "0"
blocked_page = json.loads(machine.succeed("cat /tmp/delivery-reader.out"))
assert blocked_page["items"] == [] and blocked_page["has_more"]
assert changes("bob", blocked_page["cursor"])["items"][0]["kind"] == "access_lost"
call("alice", "set-member", space["id"], bob["principal_id"], "member")

# An unprivileged nonmember sees only empty, activity-independent wakeups.
monitor = run_as("outsider", "stdbuf -oL timeout 5 dbus-monitor --system " + shlex.quote("type='signal',interface='org.commons.Collaboration1'"))
machine.succeed("(" + monitor + " > /tmp/delivery-signals.out 2>/tmp/delivery-signals.err || true) > /tmp/delivery-monitor.shell 2>&1 &")
machine.wait_until_succeeds("grep -q ChangesAvailable /tmp/delivery-signals.out")
send("alice", new_topic["id"], "private-listener-canary")
time.sleep(2)
signals = machine.succeed("cat /tmp/delivery-signals.out")
assert signals.count("member=ChangesAvailable") >= 2
assert "private-listener-canary" not in signals and new_topic["id"] not in signals
lines = signals.splitlines()
for index, line in enumerate(lines):
    if "member=ChangesAvailable" in line:
        assert index+1 == len(lines) or not lines[index+1].startswith("   "), signals

# Hold wakeups for an hour, commit, then SIGKILL before any wakeup can fire.
machine.succeed("systemctl stop commons-collaboration")
executable = machine.succeed("command -v commons-collaboration").strip()
override = "[Service]\nExecStart=\nExecStart=" + executable + " --max-page-size 2 --max-message-bytes 128 --max-event-batch 2 --retained-events 8 --wakeup-interval-seconds 3600\n"
machine.succeed("mkdir -p /run/systemd/system/commons-collaboration.service.d")
machine.succeed("printf %s " + shlex.quote(override) + " > /run/systemd/system/commons-collaboration.service.d/delivery-test.conf")
machine.succeed("systemctl daemon-reload")
machine.succeed("systemctl start commons-collaboration")
crash_cursor = begin("bob")
crash_key = key()
crash_message = send("alice", new_topic["id"], "committed-before-wakeup", crash_key)
machine.succeed("systemctl kill --kill-whom=main --signal=KILL commons-collaboration")
machine.wait_until_succeeds("commonsctl ready")
assert send("alice", new_topic["id"], "committed-before-wakeup", crash_key) == crash_message
assert changes("bob", crash_cursor)["items"][0]["message_id"] == crash_message["base"]["id"]
machine.succeed("rm /run/systemd/system/commons-collaboration.service.d/delivery-test.conf")
machine.succeed("systemctl daemon-reload")
machine.succeed("systemctl restart commons-collaboration")
assert changes("bob", crash_cursor)["items"][0]["message_id"] == crash_message["base"]["id"]

# Disable/re-enable never lets a stale authenticated connection bypass checks.
machine.succeed("commonsctl disable-user " + bob["principal_id"])
rejected("bob", "AccessDenied", "changes", crash_cursor, "--limit", "2")
rejected("bob", "AccessDenied", "begin-sync")
machine.succeed("commonsctl rebind-user " + bob["principal_id"] + " bob 1101")
read_persisted = call("bob", "read-position", topic["id"])
