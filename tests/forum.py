# Included after chat tests, using real principals, PostgreSQL and system D-Bus.
def open_forum(user, space_id, title, text, request_key=None):
    return call(user, "open-topic", space_id, title, text, "--request-key", request_key or key())


def forum_list(user, space_id, state=""):
    items = []
    cursor = ""
    for _ in range(20):
        page = call(user, "topics", space_id, "--state", state, "--cursor", cursor, "--limit", "2")
        items.extend(page["items"])
        cursor = page["next_cursor"]
        if not cursor:
            return items
    raise AssertionError("topic pagination did not finish")


forum_space = call("alice", "create-space", "Forum workflows")
fsid = forum_space["id"]
call("alice", "set-member", fsid, bob["principal_id"], "member")
call("alice", "set-member", fsid, bot["principal_id"], "member")
rejected("carol", "AccessDenied", "open-topic", fsid, "Private title", "Private opening", "--request-key", key())
rejected("helper", "AccessDenied", "open-topic", fsid, "Bot topic", "Not permitted", "--request-key", key())
rejected("alice", "InvalidInput", "open-topic", cid, "Channel", "Wrong scope", "--request-key", key())
for title, text in ((" ", "body"), ("x"*201, "body"), ("Title", " "), ("Title", "x"*129)):
    rejected("bob", "InvalidInput", "open-topic", fsid, title, text, "--request-key", key())
assert forum_list("bob", fsid) == []
forum_key = key()
start_cursor = begin("bob")
opened = open_forum("bob", fsid, "  First forum topic  ", "Opening body", forum_key)
ftid = opened["topic"]["conversation"]["id"]
opening_id = opened["opening"]["base"]["id"]
assert opened["topic"]["conversation"]["title"] == "First forum topic"
assert opened["topic"]["first_message_id"] == opening_id
assert opened["opening"]["base"]["position"] == opened["topic"]["last_position"] == 1
assert opened["topic"]["revision"] == 1 and not opened["topic"]["closed"]
assert opened["opening"]["base"]["author_id"] == bob["principal_id"]
assert open_forum("bob", fsid, "First forum topic", "Opening body", forum_key) == opened
rejected("bob", "Conflict", "open-topic", fsid, "Different title", "Opening body", "--request-key", forum_key)
rejected("bob", "Conflict", "send", ftid, "Opening body", "--request-key", forum_key)
creation_events, start_cursor = drain("bob", start_cursor)
assert [event["kind"] for event in creation_events] == ["conversation_changed", "message_changed"]
assert call("alice", "message", opening_id) == opened["opening"]
assert call("bob", "topic", ftid) == opened["topic"]
rejected("carol", "AccessDenied", "topic", ftid)
rejected("carol", "AccessDenied", "topics", fsid, "--limit", "2")
rejected("bob", "AccessDenied", "topic", cid)
rejected("bob", "InvalidInput", "topics", fsid, "--state", "bad", "--limit", "2")
rejected("bob", "InvalidInput", "topics", fsid, "--limit", "3")

# Replies and reply references go through exactly the shared message API.
reply_key = key()
reply = send("alice", ftid, "Human reply", reply_key, "--reply-to", opening_id)
bot_reply = send("helper", ftid, "Bot reply", None, "--bot", "--reply-to", reply["base"]["id"])
assert bot_reply["kind"] == "bot" and bot_reply["base"]["position"] == 3
assert call("bob", "topic", ftid)["revision"] == 1
page = messages("bob", ftid)
assert [item["base"]["id"] for item in page["items"]] == [opening_id, reply["base"]["id"]]
assert messages("bob", ftid, "--cursor", page["next_cursor"])["items"][0]["base"]["id"] == bot_reply["base"]["id"]
rejected("bob", "InvalidInput", "send", ftid, "cross-topic reply", "--request-key", key(), "--reply-to", chat_persisted["base"]["id"])

# Only space owners/moderators change topic metadata, even for the topic author.
rejected("bob", "AccessDenied", "close-topic", ftid, "1")
rejected("bob", "AccessDenied", "rename-topic", ftid, "1", "Author cannot moderate")
rejected("helper", "AccessDenied", "close-topic", ftid, "1")
rejected("carol", "AccessDenied", "close-topic", ftid, "1")
closed = call("alice", "close-topic", ftid, "1")
assert closed["closed"] and closed["revision"] == 2 and closed["last_position"] == 4
assert call("alice", "close-topic", ftid, "2") == closed
assert send("alice", ftid, "Human reply", reply_key, "--reply-to", opening_id) == reply
for user, extra in (("bob", []), ("alice", []), ("helper", ["--bot"])):
    rejected(user, "TopicClosed", "send", ftid, "blocked", "--request-key", key(), *extra)
rejected("alice", "Conflict", "reopen-topic", ftid, "1")
call("bob", "edit", opening_id, "1", "Author correction while closed")
assert call("bob", "topic", ftid)["revision"] == 2
# Closure prevents new sends, not authorized corrections or moderation.
call("alice", "hide", reply["base"]["id"], "1")
assert send("alice", ftid, "Human reply", reply_key, "--reply-to", opening_id)["base"]["hidden"]
assert open_forum("bob", fsid, "First forum topic", "Opening body", forum_key)["topic"]["closed"]
call("alice", "set-member", fsid, bob["principal_id"], "moderator")
reopened = call("bob", "reopen-topic", ftid, "2")
assert not reopened["closed"] and reopened["revision"] == 3
renamed = call("bob", "rename-topic", ftid, "3", "  Renamed topic  ")
assert renamed["revision"] == 4 and renamed["conversation"]["title"] == "Renamed topic"
assert call("bob", "rename-topic", ftid, "4", "Renamed topic") == renamed
rejected("bob", "InvalidInput", "rename-topic", ftid, "4", " ")
rejected("alice", "Conflict", "rename-topic", ftid, "3", "stale overwrite")
# Stored domain events carry true actors, never caller-supplied system authors.
all_messages = []
cursor = ""
while True:
    page = messages("bob", ftid, "--cursor", cursor)
    all_messages.extend(page["items"])
    cursor = page["next_cursor"]
    if not cursor:
        break
system = [message for message in all_messages if message["kind"] == "system"]
assert all(message["base"]["author_id"] == "00000000-0000-0000-0000-000000000002" for message in system)
events = [json.loads(message["payload_json"]) for message in system]
assert {"event":"topic_state_changed","topic_id":ftid,"actor_id":alice["principal_id"],"closed":True} in events
assert {"event":"topic_state_changed","topic_id":ftid,"actor_id":bob["principal_id"],"closed":False} in events
assert {"event":"topic_renamed","topic_id":ftid,"actor_id":bob["principal_id"],"title":"Renamed topic"} in events
rejected("bob", "AccessDenied", "edit", system[0]["base"]["id"], "1", "forge event")

# Topic/opening/idempotency/journal all roll back when the opening write fails.
failed_key = key()
failed_cursor = begin("bob")
sql("ALTER TABLE message_revisions ADD CONSTRAINT reject_openings CHECK(FALSE) NOT VALID")
rejected("bob", "Unavailable", "open-topic", fsid, "Atomic failure", "body", "--request-key", failed_key)
assert sql("SELECT count(*) FROM conversations WHERE title='Atomic failure'") == "0"
assert sql("SELECT count(*) FROM message_requests WHERE request_key='" + failed_key + "'") == "0"
assert changes("bob", failed_cursor)["items"] == []
sql("ALTER TABLE message_revisions DROP CONSTRAINT reject_openings")
recovered = open_forum("bob", fsid, "Atomic failure", "body", failed_key)
assert recovered["opening"]["base"]["position"] == 1

# Concurrent identical creations return one topic with one opening.
parallel_key = key()
results = parallel("forum-open", [command("bob", "open-topic", fsid, "Parallel topic", "one opening", "--request-key", parallel_key)] * 4)
assert all(code == 0 for code, _ in results), results
opened_parallel = [json.loads(output) for _, output in results]
assert len({item["topic"]["conversation"]["id"] for item in opened_parallel}) == 1
parallel_id = opened_parallel[0]["topic"]["conversation"]["id"]
assert sql("SELECT count(*) FROM messages WHERE conversation_id='" + parallel_id + "'") == "1"
# Competing metadata writes cannot silently overwrite each other.
results = parallel("forum-rename", [command("bob", "rename-topic", parallel_id, "1", title) for title in ("Name A", "Name B")])
assert sorted(code == 0 for code, _ in results) == [False, True], results
assert all(code == 0 or "Conflict" in output for code, output in results)

page = call("bob", "topics", fsid, "--limit", "1")
assert page["next_cursor"]
rejected("alice", "InvalidCursor", "topics", fsid, "--limit", "1", "--cursor", page["next_cursor"])
rejected("bob", "InvalidCursor", "topics", fsid, "--state", "open", "--limit", "1", "--cursor", page["next_cursor"])
rejected("bob", "InvalidCursor", "topics", space["id"], "--limit", "1", "--cursor", page["next_cursor"])
assert len(forum_list("bob", fsid)) == 3
assert forum_list("bob", fsid, "closed") == []
call("alice", "close-topic", parallel_id, "2")
assert [item["conversation"]["id"] for item in forum_list("bob", fsid, "closed")] == [parallel_id]
assert len(forum_list("bob", fsid, "open")) == 2

# A send waiting on the scope lock must observe a closure committed during wait.
race = open_forum("bob", fsid, "Closure race", "opening")
race_id = race["topic"]["conversation"]["id"]
script = (
    "BEGIN;\nSELECT id FROM access_scopes WHERE id='" + fsid + "' FOR UPDATE;\n"
    "\\! touch /tmp/forum-locked\n"
    "\\! timeout 120 sh -c 'until test -e /tmp/release-forum; do sleep 0.1; done'\n"
    "UPDATE conversations SET closed=TRUE,topic_revision=topic_revision+1 WHERE id='" + race_id + "';\nCOMMIT;\n"
)
machine.succeed("printf %s " + shlex.quote(script) + " > /tmp/forum-close.sql")
machine.succeed("(" + run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /tmp/forum-close.sql") + " > /tmp/forum-close.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/forum-locked")
race_key = key()
writer = command("bob", "send", race_id, "must not slip through", "--request-key", race_key)
machine.succeed("(test_exit=0; " + writer + " > /tmp/forum-writer.out 2>&1 || test_exit=$?; echo $test_exit > /tmp/forum-writer.exit) > /tmp/forum-writer.shell 2>&1 &")
machine.wait_until_succeeds(run_as("commons-collaboration", "psql -d commons-collaboration -At -c " + shlex.quote(wait_sql)) + " | grep -qx 1")
machine.succeed("touch /tmp/release-forum")
machine.wait_until_succeeds("test -e /tmp/forum-writer.exit")
assert machine.succeed("cat /tmp/forum-writer.exit").strip() != "0"
machine.succeed("grep TopicClosed /tmp/forum-writer.out")
assert sql("SELECT count(*) FROM message_requests WHERE request_key='" + race_key + "'") == "0"
assert sql("SELECT next_position FROM conversations WHERE id='" + race_id + "'") == "2"
call("alice", "reopen-topic", race_id, "2")
assert send("bob", race_id, "must not slip through", race_key)["base"]["position"] == 3

# Failed system event insertion cannot leave a topic closed or renamed.
revision = call("alice", "topic", race_id)["revision"]
sql("ALTER TABLE messages ADD CONSTRAINT reject_forum_events CHECK(kind<>'system') NOT VALID")
rejected("alice", "Unavailable", "close-topic", race_id, str(revision))
assert not call("alice", "topic", race_id)["closed"]
assert call("alice", "topic", race_id)["revision"] == revision
rejected("alice", "Unavailable", "rename-topic", race_id, str(revision), "Must roll back")
assert call("alice", "topic", race_id)["conversation"]["title"] == "Closure race"
sql("ALTER TABLE messages DROP CONSTRAINT reject_forum_events")

# Retries never return an opening body after it was hidden, or after access loss.
call("alice", "hide", opening_id, "2")
retried = open_forum("bob", fsid, "First forum topic", "Opening body", forum_key)
assert retried["opening"]["base"]["hidden"] and not retried["opening"]["payload_json"]
assert retried["topic"]["conversation"]["title"] == "Renamed topic"
call("alice", "set-member", fsid, bob["principal_id"], "none")
rejected("bob", "AccessDenied", "open-topic", fsid, "First forum topic", "Opening body", "--request-key", forum_key)
rejected("bob", "AccessDenied", "topic", ftid)
rejected("bob", "AccessDenied", "topics", fsid, "--limit", "1", "--cursor", page["next_cursor"])
call("alice", "set-member", fsid, bob["principal_id"], "member")
forum_persisted = call("alice", "close-topic", ftid, "4")
forum_persisted_bob = call("bob", "topic", ftid)
machine.succeed("systemctl restart commons-collaboration")
assert call("bob", "topic", ftid) == forum_persisted_bob
assert open_forum("bob", fsid, "First forum topic", "Opening body", forum_key)["opening"]["base"]["hidden"]
# The new slice advances bounded journals; retain a fresh reboot checkpoint.
crash_cursor = begin("bob")
