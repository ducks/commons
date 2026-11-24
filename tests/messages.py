# Included after the conversation tests in the real multi-user VM.
import uuid


def key():
    return str(uuid.uuid4())


def send(user, conversation, text, request_key=None, *extra):
    return call(user, "send", conversation, text, "--request-key", request_key or key(), *extra)


def messages(user, conversation, *extra):
    return call(user, "messages", conversation, "--limit", "2", *extra)


def parallel(label, commands):
    for index, cmd in enumerate(commands):
        path = "/tmp/" + label + str(index)
        machine.succeed("(test_exit=0; " + cmd + " > " + path + ".out 2>&1 || test_exit=$?; echo $test_exit > " + path + ".exit) > " + path + ".shell 2>&1 &")
    results = []
    for index in range(len(commands)):
        path = "/tmp/" + label + str(index)
        machine.wait_until_succeeds("test -e " + path + ".exit")
        results.append((int(machine.succeed("cat " + path + ".exit")), machine.succeed("cat " + path + ".out")))
    return results


bot = json.loads(machine.succeed("commonsctl bind-bot helper"))
assert json.loads(machine.succeed("commonsctl bind-bot helper")) == bot
machine.fail("commonsctl bind-user helper")
machine.fail("commonsctl bind-bot alice")
rejected("alice", "AccessDenied", "bind-bot", "helper")
rejected("helper", "AccessDenied", "create-channel", "bot-owned")
rejected("alice", "InvalidInput", "set-member", space["id"], bot["principal_id"], "moderator")
for scope_id in (space["id"], channel["id"]):
    call("alice", "set-member", scope_id, bot["principal_id"], "member")

# All three variants use the same lifecycle in channels and topics.
for conversation in (channel, topic):
    cid = conversation["id"]
    request_key = key()
    first = send("alice", cid, "initial **Markdown** <script>not rendered</script>", request_key)
    assert first["kind"] == "user" and first["base"]["author_id"] == alice["principal_id"]
    assert first["base"]["position"] == 1 and first["base"]["revision"] == 1
    assert send("alice", cid, "initial **Markdown** <script>not rendered</script>", request_key) == first
    rejected("alice", "Conflict", "send", cid, "different", "--request-key", request_key)
    rejected("carol", "AccessDenied", "message", first["base"]["id"])
    rejected("carol", "AccessDenied", "history", first["base"]["id"], "--limit", "2")
    rejected("carol", "AccessDenied", "messages", cid, "--limit", "2")
    rejected("carol", "AccessDenied", "send", cid, "private", "--request-key", key())
    rejected("alice", "AccessDenied", "send", cid, "spoof", "--request-key", key(), "--bot")
    rejected("helper", "AccessDenied", "send", cid, "spoof", "--request-key", key())
    invocation = key()
    automated = send("helper", cid, "bot text", None, "--bot", "--invocation-id", invocation, "--reply-to", first["base"]["id"])
    assert automated["kind"] == "bot" and automated["base"]["author_id"] == bot["principal_id"]
    assert automated["base"]["position"] == 2 and automated["base"]["reply_to"] == first["base"]["id"]
    assert json.loads(automated["payload_json"])["invocation_id"] == invocation
    rejected("alice", "AccessDenied", "edit", automated["base"]["id"], "1", "impersonate")
    edited_bot = call("helper", "edit", automated["base"]["id"], "1", "bot edited")
    assert json.loads(edited_bot["payload_json"])["invocation_id"] == invocation
    edited = call("alice", "edit", first["base"]["id"], "1", "edited")
    assert edited["base"]["revision"] == 2 and edited["base"]["position"] == 1
    rejected("alice", "Conflict", "edit", first["base"]["id"], "1", "lost update")
    history = call("bob", "history", first["base"]["id"], "--limit", "1")
    assert len(history["items"]) == 1 and history["next_cursor"]
    assert history["items"][0]["payload_json"] == first["payload_json"]
    next_history = call("bob", "history", first["base"]["id"], "--limit", "1", "--cursor", history["next_cursor"])
    assert json.loads(next_history["items"][0]["payload_json"])["text"] == "edited"
    rejected("bob", "AccessDenied", "hide", first["base"]["id"], "2")
    hidden_message = call("alice", "hide", first["base"]["id"], "2")
    assert hidden_message["base"]["hidden"] and hidden_message["base"]["position"] == 1 and hidden_message["base"]["revision"] == 3
    assert not hidden_message["payload_json"]
    assert call("bob", "message", first["base"]["id"]) == hidden_message
    assert send("alice", cid, "initial **Markdown** <script>not rendered</script>", request_key) == hidden_message
    for reader in ("alice", "bob", "helper"):
        rejected(reader, "AccessDenied", "history", first["base"]["id"], "--limit", "2")
    rejected("bob", "AccessDenied", "history", first["base"]["id"], "--limit", "1", "--cursor", history["next_cursor"])
    rejected("alice", "Conflict", "edit", first["base"]["id"], "3", "unhide")
    page = messages("bob", cid)
    assert len(page["items"]) == 2 and not page["items"][0]["payload_json"] and page["next_cursor"]
    event = messages("bob", cid, "--cursor", page["next_cursor"])["items"][0]
    assert event["kind"] == "system" and event["base"]["position"] == 3
    assert event["base"]["author_id"] == "00000000-0000-0000-0000-000000000002"
    assert json.loads(event["payload_json"]) == {"event": "message_hidden", "message_id": first["base"]["id"], "actor_id": alice["principal_id"]}
    rejected("alice", "AccessDenied", "edit", event["base"]["id"], "1", "forge")
    rejected("alice", "AccessDenied", "hide", event["base"]["id"], "1")
    rejected("alice", "InvalidCursor", "messages", cid, "--limit", "2", "--cursor", page["next_cursor"])

# Input shape has no author/kind fields; system sends have no public method.
machine.fail(run_as("alice", "dbus-send --system --print-reply --dest=org.commons.Collaboration /org/commons/Collaboration org.commons.Collaboration1.SendSystemMessage string:spoof"))
machine.fail(run_as("alice", "dbus-send --system --print-reply --dest=org.commons.Collaboration /org/commons/Collaboration org.commons.Collaboration1.SendUserMessage string:spoof"))
for text in (" ", "x" * 129, "é" * 65):
    rejected("alice", "InvalidInput", "send", topic["id"], text, "--request-key", key())
send("alice", topic["id"], "é" * 64)
rejected("alice", "InvalidInput", "send", topic["id"], "ok", "--request-key", "bad")
rejected("helper", "InvalidInput", "send", topic["id"], "ok", "--request-key", key(), "--bot", "--invocation-id", "bad")
rejected("alice", "InvalidInput", "edit", automated["base"]["id"], "2", "x" * 129)
rejected("alice", "InvalidInput", "send", channel["id"], "cross-conversation", "--request-key", key(), "--reply-to", first["base"]["id"])
rejected("alice", "InvalidInput", "messages", topic["id"], "--limit", "3")

# Parallel processes use separate authenticated bus connections.
concurrent = parallel("message-sends", [command("alice", "send", topic2["id"], str(i), "--request-key", key()) for i in range(6)])
assert all(code == 0 for code, _ in concurrent), concurrent
sent = [json.loads(output) for _, output in concurrent]
assert sorted(item["base"]["position"] for item in sent) == list(range(1, 7))
assert len({item["base"]["id"] for item in sent}) == 6
retry_key = key()
retried = parallel("message-retries", [command("alice", "send", topic2["id"], "one", "--request-key", retry_key)] * 4)
assert all(code == 0 for code, _ in retried), retried
assert len({json.loads(output)["base"]["id"] for _, output in retried}) == 1
assert sql("SELECT count(*) FROM messages WHERE conversation_id='" + topic2["id"] + "'") == "7"
# The same request key is independent for different authenticated principals.
bob_retry = send("bob", topic2["id"], "one", retry_key)
assert bob_retry["base"]["position"] == 8
rejected("alice", "Conflict", "send", topic["id"], "one", "--request-key", retry_key)
editing = sent[0]["base"]["id"]
edits = parallel("message-edits", [command("alice", "edit", editing, "1", str(i)) for i in range(2)])
assert sorted(code == 0 for code, _ in edits) == [False, True], edits
assert all(code == 0 or "Conflict" in output for code, output in edits)
assert call("alice", "message", editing)["base"]["revision"] == 2

# Moderator hides are attributable and transactional.
call("alice", "set-member", space["id"], bob["principal_id"], "moderator")
moderated = call("bob", "hide", editing, "2")
assert moderated["base"]["hidden"]
assert sql("SELECT payload->>'actor_id' FROM messages WHERE conversation_id='" + topic2["id"] + "' AND kind='system'") == bob["principal_id"]
call("alice", "set-member", space["id"], bob["principal_id"], "member")

# Unknown extensions remain addressable and ordered, but never expose raw JSON.
unknown = send("alice", topic2["id"], "future")
unknown_id = unknown["base"]["id"]
sql("UPDATE messages SET kind='future',payload='{\"html\":\"<script>secret</script>\"}' WHERE id='" + unknown_id + "'")
fallback = call("bob", "message", unknown_id)
assert fallback["kind"] == "future" and not fallback["payload_json"]
assert not call("bob", "history", unknown_id, "--limit", "2")["items"][0]["payload_json"]
rejected("alice", "AccessDenied", "edit", unknown_id, "1", "replace unknown")

# A held scope lock forces a history request to wait for a hide to commit.
protected = send("alice", topic["id"], "must never escape")
mid = protected["base"]["id"]
script = (
    "BEGIN;\nSELECT id FROM access_scopes WHERE id='" + space["id"] + "' FOR UPDATE;\n"
    "\\! touch /tmp/hide-locked\n"
    "\\! timeout 120 sh -c 'until test -e /tmp/release-hide; do sleep 0.1; done'\n"
    "UPDATE messages SET hidden=TRUE,payload=NULL,revision=revision+1 WHERE id='" + mid + "';\nCOMMIT;\n"
)
machine.succeed("printf %s " + shlex.quote(script) + " > /tmp/hide.sql")
machine.succeed("(" + run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /tmp/hide.sql") + " > /tmp/hide.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/hide-locked")
reader = command("bob", "history", mid, "--limit", "2")
machine.succeed("(test_exit=0; " + reader + " > /tmp/history.out 2>&1 || test_exit=$?; echo $test_exit > /tmp/history.exit) > /tmp/history.shell 2>&1 &")
machine.wait_until_succeeds(run_as("commons-collaboration", "psql -d commons-collaboration -At -c " + shlex.quote(wait_sql)) + " | grep -qx 1")
machine.succeed("touch /tmp/release-hide")
machine.wait_until_succeeds("test -e /tmp/history.exit")
assert machine.succeed("cat /tmp/history.exit").strip() != "0"
output = machine.succeed("cat /tmp/history.out")
assert "AccessDenied" in output and "must never escape" not in output

page = messages("bob", topic2["id"])
call("alice", "set-member", space["id"], bob["principal_id"], "none")
rejected("bob", "AccessDenied", "messages", topic2["id"], "--limit", "2", "--cursor", page["next_cursor"])
rejected("bob", "AccessDenied", "send", topic2["id"], "one", "--request-key", retry_key)
rejected("bob", "AccessDenied", "history", sent[1]["base"]["id"], "--limit", "2")
call("alice", "set-member", space["id"], bob["principal_id"], "member")
machine.succeed("commonsctl disable-user " + bot["principal_id"])
rejected("helper", "AccessDenied", "message", sent[1]["base"]["id"])
rejected("helper", "AccessDenied", "send", topic2["id"], "disabled", "--request-key", key(), "--bot")
machine.succeed("commonsctl rebind-user " + bot["principal_id"] + " helper 1110")

# Retry state and revisions survive daemon restarts and the later full reboot.
persist_key = key()
persisted = send("alice", topic2["id"], "persisted", persist_key)
machine.succeed("systemctl restart commons-collaboration")
assert send("alice", topic2["id"], "persisted", persist_key) == persisted
rejected("bob", "InvalidCursor", "messages", topic2["id"], "--limit", "2", "--cursor", page["next_cursor"])
