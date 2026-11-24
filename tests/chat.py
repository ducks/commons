# Included after delivery tests, with small configured limits.
def chat_send(user, cid, text, request_key=None, mentions=(), bot=False, reply=""):
    args = ["chat-send", cid, text, "--request-key", request_key or key()]
    for principal in mentions:
        args += ["--mention", principal]
    if bot:
        args += ["--bot"]
    if reply:
        args += ["--reply-to", reply]
    return call(user, *args)


def chats(user):
    items = []
    cursor = ""
    for _ in range(20):
        page = call(user, "chats", "--cursor", cursor, "--limit", "2")
        items.extend(page["items"])
        cursor = page["next_cursor"]
        if not cursor:
            return items
    raise AssertionError("chat pagination did not finish")


def summary(user, cid):
    return next(item for item in chats(user) if item["channel"]["id"] == cid)


def activity(user, cid, *extra):
    return call(user, "activity", cid, "--limit", "2", *extra)


chat = call("alice", "create-channel", "Chat workflow")
cid = chat["id"]
for principal in (bob["principal_id"], bot["principal_id"]):
    call("alice", "set-member", cid, principal, "member")
assert summary("bob", cid)["unread_count"] == 0
assert cid not in [item["channel"]["id"] for item in chats("carol")]
assert all(item["channel"]["kind"] == "channel" for item in chats("alice"))
rejected("bob", "InvalidInput", "chats", "--limit", "3")
rejected("bob", "InvalidInput", "chat-send", topic["id"], "not a channel", "--request-key", key())
rejected("carol", "AccessDenied", "chat-send", cid, "not a member", "--request-key", key())
rejected("alice", "AccessDenied", "chat-send", cid, "spoof bot", "--request-key", key(), "--bot")
rejected("helper", "AccessDenied", "chat-send", cid, "spoof human", "--request-key", key())

chat_cursor = begin("bob")
literal = chat_send("alice", cid, "@bob is plain text")
assert call("bob", "mentions", literal["base"]["id"]) == []
first = chat_send("alice", cid, "Explicit recipient", mentions=[bob["principal_id"]])
automated = chat_send("helper", cid, "Automated reply", mentions=[bob["principal_id"]], bot=True, reply=first["base"]["id"])
assert automated["kind"] == "bot"
retry_key = key()
mentioned = chat_send("alice", cid, "Two recipients", retry_key, [bob["principal_id"], bot["principal_id"]])
assert chat_send("alice", cid, "Two recipients", retry_key, [bot["principal_id"], bob["principal_id"]]) == mentioned
assert call("bob", "mentions", mentioned["base"]["id"]) == sorted([bob["principal_id"], bot["principal_id"]])
rejected("alice", "Conflict", "chat-send", cid, "Two recipients", "--request-key", retry_key, "--mention", bob["principal_id"])
rejected("alice", "Conflict", "send", cid, "Two recipients", "--request-key", retry_key)
rejected("carol", "AccessDenied", "mentions", mentioned["base"]["id"])
for recipients in ([carol["principal_id"]], ["bad"], [bob["principal_id"]] * 3):
    args = ["chat-send", cid, "invalid mention", "--request-key", key()]
    for principal in recipients:
        args += ["--mention", principal]
    rejected("alice", "InvalidInput", *args)
assert summary("bob", cid)["unread_count"] == 2 and summary("bob", cid)["unread_capped"]
assert summary("bob", cid)["mention_count"] == 2 and summary("bob", cid)["mentions_capped"]
assert summary("alice", cid)["unread_count"] == 1  # Only the bot's reply.
chat_send("bob", cid, "My own reply")
assert summary("bob", cid)["mention_count"] == 2
call("alice", "hide", first["base"]["id"], "1")
assert call("bob", "mentions", first["base"]["id"]) == []
assert summary("bob", cid)["mention_count"] == 2 and not summary("bob", cid)["mentions_capped"]
assert summary("bob", cid)["unread_capped"]
events, chat_cursor = drain("bob", chat_cursor)
assert len(events) == 7 and all(event["kind"] == "message_changed" for event in events)
# The same message IDs are visible through shared history and catch-up APIs.
assert call("bob", "message", automated["base"]["id"]) == automated
page = messages("bob", cid)
assert page["items"][0]["base"]["id"] == literal["base"]["id"]
assert page["items"][1]["base"]["hidden"]
head = summary("bob", cid)["last_position"]
call("bob", "mark-read", cid, str(head))
assert summary("bob", cid)["unread_count"] == summary("bob", cid)["mention_count"] == 0
call("helper", "edit", automated["base"]["id"], "1", "Edited text, same explicit recipients")
assert call("bob", "mentions", automated["base"]["id"]) == [bob["principal_id"]]
assert summary("bob", cid)["unread_count"] == 0
# Duplicate recipients normalize to one; self-mentions do not become unread.
self_message = chat_send("bob", cid, "Self", mentions=[bob["principal_id"], bob["principal_id"]])
assert call("bob", "mentions", self_message["base"]["id"]) == [bob["principal_id"]]
assert summary("bob", cid)["unread_count"] == 0

# Mention inserts are atomic with message/order/journal/retry writes.
head = sql("SELECT next_position FROM conversations WHERE id='" + cid + "'")
failed_key = key()
sql("ALTER TABLE message_mentions ADD CONSTRAINT reject_mentions CHECK(FALSE) NOT VALID")
rejected("alice", "Unavailable", "chat-send", cid, "rolled back", "--request-key", failed_key, "--mention", bob["principal_id"])
assert sql("SELECT next_position FROM conversations WHERE id='" + cid + "'") == head
assert sql("SELECT count(*) FROM message_requests WHERE request_key='" + failed_key + "'") == "0"
sql("ALTER TABLE message_mentions DROP CONSTRAINT reject_mentions")
assert chat_send("alice", cid, "rolled back", failed_key, [bob["principal_id"]])["base"]["position"] == int(head)

# Presence is a lease, not a message, journal event, or permanent membership.
activity_cursor = begin("bob")
rejected("carol", "AccessDenied", "presence", cid, "true")
rejected("carol", "AccessDenied", "activity", cid, "--limit", "2")
rejected("bob", "InvalidInput", "typing", topic["id"], "true")
call("alice", "presence", cid, "true")
call("bob", "typing", cid, "true")
online = activity("bob", cid)["items"]
assert {item["principal_id"] for item in online} == {alice["principal_id"], bob["principal_id"]}
assert next(item for item in online if item["principal_id"] == bob["principal_id"])["typing"]
assert all(0 < item["expires_in_ms"] <= 4000 for item in online)
rejected("helper", "CapacityExceeded", "presence", cid, "true")
# Existing leases can refresh even at the cap.
call("alice", "presence", cid, "true")
small = call("bob", "activity", cid, "--limit", "1")
assert small["next_cursor"]
rejected("alice", "InvalidCursor", "activity", cid, "--limit", "1", "--cursor", small["next_cursor"])
assert len(call("bob", "activity", cid, "--limit", "1", "--cursor", small["next_cursor"])["items"]) == 1
assert changes("bob", activity_cursor)["items"] == []
time.sleep(1.2)
assert not any(item["typing"] for item in activity("bob", cid)["items"])
call("bob", "typing", cid, "true")
call("bob", "typing", cid, "false")
assert not any(item["typing"] for item in activity("bob", cid)["items"])
call("alice", "presence", cid, "false")
call("helper", "presence", cid, "true")
assert next(item for item in activity("bob", cid)["items"] if item["principal_id"] == bot["principal_id"])["kind"] == "bot"
call("helper", "presence", cid, "false")

# Membership loss immediately purges the lease; rejoining does not resurrect it.
call("bob", "presence", cid, "true")
call("alice", "set-member", cid, bob["principal_id"], "none")
assert activity("alice", cid)["items"] == []
rejected("bob", "AccessDenied", "typing", cid, "true")
assert cid not in [item["channel"]["id"] for item in chats("bob")]
rejected("alice", "InvalidInput", "chat-send", cid, "removed target", "--request-key", key(), "--mention", bob["principal_id"])
call("alice", "set-member", cid, bob["principal_id"], "member")
assert activity("alice", cid)["items"] == []
call("bob", "presence", cid, "true")
machine.succeed("commonsctl disable-user " + bob["principal_id"])
assert activity("alice", cid)["items"] == []
rejected("alice", "InvalidInput", "chat-send", cid, "disabled target", "--request-key", key(), "--mention", bob["principal_id"])
machine.succeed("commonsctl rebind-user " + bob["principal_id"] + " bob 1101")
assert activity("alice", cid)["items"] == []
call("bob", "presence", cid, "true")
machine.succeed("gpasswd -d bob commons-members")
assert activity("alice", cid)["items"] == []
machine.succeed("usermod -a -G commons-members bob")
assert activity("alice", cid)["items"] == []

# Kill a client with an open bus connection without sending an offline update.
machine.succeed("install -d -m 777 /tmp/chat-client")
probe = run_as("bob", "python3 /etc/chat-probe.py " + cid)
machine.succeed("(" + probe + " > /tmp/chat-probe.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/chat-client/pid")
assert len(activity("alice", cid)["items"]) == 1
machine.succeed("kill -KILL " + machine.succeed("cat /tmp/chat-client/pid").strip())
time.sleep(4.2)
assert activity("alice", cid)["items"] == []
# Expired entries release capacity, and daemon restart discards all leases.
call("alice", "presence", cid, "true")
call("bob", "typing", cid, "true")
machine.succeed("systemctl restart commons-collaboration")
assert activity("alice", cid)["items"] == []
rejected("bob", "InvalidCursor", "activity", cid, "--limit", "1", "--cursor", small["next_cursor"])

# Force a typing mutation to wait, then revoke before its membership check.
script = (
    "BEGIN;\nSELECT id FROM access_scopes WHERE id='" + cid + "' FOR UPDATE;\n"
    "\\! touch /tmp/chat-locked\n"
    "\\! timeout 120 sh -c 'until test -e /tmp/release-chat; do sleep 0.1; done'\n"
    "DELETE FROM memberships WHERE scope_id='" + cid + "' AND principal_id='" + bob["principal_id"] + "';\nCOMMIT;\n"
)
machine.succeed("printf %s " + shlex.quote(script) + " > /tmp/chat-revoke.sql")
machine.succeed("(" + run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /tmp/chat-revoke.sql") + " > /tmp/chat-revoke.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/chat-locked")
writer = command("bob", "typing", cid, "true")
machine.succeed("(test_exit=0; " + writer + " > /tmp/chat-writer.out 2>&1 || test_exit=$?; echo $test_exit > /tmp/chat-writer.exit) > /tmp/chat-writer.shell 2>&1 &")
machine.wait_until_succeeds(run_as("commons-collaboration", "psql -d commons-collaboration -At -c " + shlex.quote(wait_sql)) + " | grep -qx 1")
machine.succeed("touch /tmp/release-chat")
machine.wait_until_succeeds("test -e /tmp/chat-writer.exit")
assert machine.succeed("cat /tmp/chat-writer.exit").strip() != "0"
machine.succeed("grep AccessDenied /tmp/chat-writer.out")
call("alice", "set-member", cid, bob["principal_id"], "member")
assert activity("alice", cid)["items"] == []

# Ephemeral features can be disabled while durable chat continues to work.
executable = machine.succeed("command -v commons-collaboration").strip()
override = "[Service]\nExecStart=\nExecStart=" + executable + " --max-page-size 2 --max-message-bytes 128 --max-event-batch 2 --retained-events 8 --disable-activity\n"
machine.succeed("mkdir -p /run/systemd/system/commons-collaboration.service.d")
machine.succeed("printf %s " + shlex.quote(override) + " > /run/systemd/system/commons-collaboration.service.d/chat-test.conf")
machine.succeed("systemctl daemon-reload")
machine.succeed("systemctl restart commons-collaboration")
rejected("bob", "Unavailable", "presence", cid, "true")
rejected("bob", "Unavailable", "activity", cid, "--limit", "2")
chat_persisted = chat_send("alice", cid, "still works", mentions=[bob["principal_id"]])
machine.succeed("rm /run/systemd/system/commons-collaboration.service.d/chat-test.conf")
machine.succeed("systemctl daemon-reload")
machine.succeed("systemctl restart commons-collaboration")
chat_summary_persisted = summary("bob", cid)
assert call("bob", "mentions", chat_persisted["base"]["id"]) == [bob["principal_id"]]
# Refresh prior slice's checkpoint after this slice legitimately advances streams.
crash_cursor = begin("bob")
