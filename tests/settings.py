# Real PostgreSQL/system-bus tests; included after forum workflows.
def preferences(user, level, timezone="UTC", theme="system"):
    revision = call(user, "settings")["revision"]
    return call(user, "set-preferences", str(revision), timezone, theme, level)


def muted(user, conversation, value):
    revision = call(user, "conversation-preferences", conversation)["revision"]
    return call(user, "set-muted", conversation, str(revision), str(value).lower())


settings_initial = call("bob", "settings")
assert settings_initial == {
    "profile": {"principal_id": bob["principal_id"], "kind": "human", "display_name": "Member", "avatar": "circle"},
    "revision": 1, "timezone": "UTC", "theme": "system", "notification_level": "all",
}
assert call("helper", "settings")["profile"]["kind"] == "bot"
assert call("helper", "settings")["profile"]["display_name"] == "Bot"
assert call("alice", "settings-options") == {
    "avatars": ["circle", "square", "triangle", "diamond"],
    "themes": ["system", "light", "dark"], "notification_levels": ["all", "mentions", "none"],
}
rejected("outsider", "AccessDenied", "settings")
rejected("carol", "AccessDenied", "profile", bob["principal_id"])
rejected("bob", "AccessDenied", "profile", "00000000-0000-0000-0000-000000000099")
settings_bob_cursor, settings_alice_cursor = begin("bob"), begin("alice")
settings_named = call("bob", "set-profile", "1", " System ", "diamond")
assert settings_named["revision"] == 2 and settings_named["profile"]["kind"] == "human"
assert settings_named["profile"]["display_name"] == "System"
assert call("alice", "profile", bob["principal_id"]) == settings_named["profile"]
assert call("bob", "profile", bob["principal_id"]) == settings_named["profile"]
assert call("bob", "whoami") == bob
assert call("bob", "profile", "00000000-0000-0000-0000-000000000002")["kind"] == "system"
assert call("bob", "set-profile", "2", "System", "diamond") == settings_named
settings_events, _ = drain("bob", settings_bob_cursor)
assert len(settings_events) == 1 and settings_events[0]["kind"] == "settings_changed"
assert all(settings_events[0][field] == "" for field in ("scope_id", "conversation_id", "message_id"))
assert changes("alice", settings_alice_cursor)["items"] == []
rejected("bob", "Conflict", "set-profile", "1", "stale", "circle")
for name, avatar in ((" ", "circle"), ("x"*81, "circle"), ("bad\nname", "circle"), ("Name", "https://example.org/avatar")):
    rejected("bob", "InvalidInput", "set-profile", "2", name, avatar)
for timezone, theme, level in (("Mars/Olympus", "dark", "all"), ("UTC", "bad", "all"), ("UTC", "dark", "bad")):
    rejected("bob", "InvalidInput", "set-preferences", "2", timezone, theme, level)
machine.succeed(run_as("bob", "python3 /etc/settings-probe.py " + alice["principal_id"]))
assert call("bob", "settings") == settings_named
assert call("alice", "settings")["revision"] == 1
assert call("bob", "whoami") == bob

# Profile and preferences share a revision, preventing lost updates across forms.
settings_results = parallel("settings-cas", [
    command("bob", "set-profile", "2", "Bob", "square"),
    command("bob", "set-preferences", "2", "UTC", "dark", "mentions"),
])
assert sorted(code == 0 for code, _ in settings_results) == [False, True], settings_results
assert all(code == 0 or "Conflict" in output for code, output in settings_results)
assert call("bob", "settings")["revision"] == 3
# A user with no scopes still receives private settings changes.
settings_carol_cursor = begin("carol")
call("carol", "set-profile", "1", "Carol", "triangle")
assert changes("carol", settings_carol_cursor)["items"][0]["kind"] == "settings_changed"

# Profile access must recheck membership after a lock wait.
settings_profile_scope = call("carol", "create-channel", "Profile visibility")["id"]
call("carol", "set-member", settings_profile_scope, bob["principal_id"], "member")
assert call("bob", "profile", carol["principal_id"])["display_name"] == "Carol"
settings_lock_script = (
    "BEGIN;\nSELECT id FROM access_scopes WHERE id='" + settings_profile_scope + "' FOR UPDATE;\n"
    "\\! touch /tmp/settings-profile-locked\n"
    "\\! timeout 120 sh -c 'until test -e /tmp/release-settings-profile; do sleep 0.1; done'\n"
    "DELETE FROM memberships WHERE scope_id='" + settings_profile_scope + "' AND principal_id='" + bob["principal_id"] + "';\nCOMMIT;\n"
)
machine.succeed("printf %s " + shlex.quote(settings_lock_script) + " > /tmp/settings-profile.sql")
machine.succeed("(" + run_as("commons-collaboration", "psql -d commons-collaboration -v ON_ERROR_STOP=1 -f /tmp/settings-profile.sql") + " > /tmp/settings-profile.log 2>&1) &")
machine.wait_until_succeeds("test -e /tmp/settings-profile-locked")
settings_reader = command("bob", "profile", carol["principal_id"])
machine.succeed("(test_exit=0; " + settings_reader + " > /tmp/settings-reader.out 2>&1 || test_exit=$?; echo $test_exit > /tmp/settings-reader.exit) > /tmp/settings-reader.shell 2>&1 &")
machine.wait_until_succeeds(run_as("commons-collaboration", "psql -d commons-collaboration -At -c " + shlex.quote(wait_sql)) + " | grep -qx 1")
machine.succeed("touch /tmp/release-settings-profile")
machine.wait_until_succeeds("test -e /tmp/settings-reader.exit")
assert machine.succeed("cat /tmp/settings-reader.exit").strip() != "0"
machine.succeed("grep AccessDenied /tmp/settings-reader.out")

# Timezone has observable formatting behavior, including daylight savings.
preferences("bob", "all")
assert call("bob", "format-timestamp", "0") == {"local_time": "1970-01-01 00:00:00", "timezone": "UTC", "utc_offset_seconds": 0}
preferences("bob", "all", "America/New_York", "dark")
assert call("bob", "format-timestamp", "0") == {"local_time": "1969-12-31 19:00:00", "timezone": "America/New_York", "utc_offset_seconds": -18000}
assert call("bob", "format-timestamp", "1719835200000") == {"local_time": "2024-07-01 08:00:00", "timezone": "America/New_York", "utc_offset_seconds": -14400}
rejected("bob", "InvalidInput", "format-timestamp", "253402300800000")

settings_channel = call("alice", "create-channel", "Notification policy")
settings_cid = settings_channel["id"]
for principal in (bob["principal_id"], bot["principal_id"]):
    call("alice", "set-member", settings_cid, principal, "member")
settings_plain = chat_send("alice", settings_cid, "@bob literal")
settings_mention = chat_send("alice", settings_cid, "Explicit mention", mentions=[bob["principal_id"]])
settings_bot = chat_send("helper", settings_cid, "Bot mention", bot=True, mentions=[bob["principal_id"]])
settings_self = chat_send("bob", settings_cid, "Own message", mentions=[bob["principal_id"]])
settings_read = call("bob", "read-position", settings_cid)
for level in ("all", "mentions", "none"):
    preferences("bob", level)
    for is_muted in (False, True):
        muted("bob", settings_cid, is_muted)
        counts = call("bob", "notifications", settings_cid)
        assert counts["unread_count"] == 2 and counts["unread_capped"]
        assert counts["mention_count"] == 2 and not counts["mentions_capped"]
        assert counts["attention_count"] == (0 if is_muted or level == "none" else 2)
        assert counts["attention_capped"] == (not is_muted and level == "all")
        for message, expected in ((settings_plain, level == "all"), (settings_mention, level != "none"), (settings_bot, level != "none"), (settings_self, False)):
            decision = call("bob", "should-notify", message["base"]["id"])
            assert decision["notify"] == (expected and not is_muted), (level, is_muted, decision)
        assert call("bob", "read-position", settings_cid) == settings_read
        assert call("bob", "message", settings_plain["base"]["id"]) == settings_plain
rejected("carol", "AccessDenied", "notifications", settings_cid)
rejected("carol", "AccessDenied", "should-notify", settings_plain["base"]["id"])
rejected("carol", "AccessDenied", "set-muted", settings_cid, "1", "true")
preferences("bob", "all")
muted("bob", settings_cid, False)
settings_mute = call("bob", "conversation-preferences", settings_cid)
assert call("bob", "set-muted", settings_cid, str(settings_mute["revision"]), "false") == settings_mute
rejected("bob", "Conflict", "set-muted", settings_cid, "1", "true")
call("alice", "hide", settings_plain["base"]["id"], "1")
assert call("bob", "should-notify", settings_plain["base"]["id"])["reason"] == "hidden"
call("bob", "mark-read", settings_cid, str(settings_bot["base"]["position"]))
assert call("bob", "should-notify", settings_mention["base"]["id"])["reason"] == "already_read"
assert call("bob", "notifications", settings_cid)["attention_count"] == 0
# Muting affects attention, not durable content delivery.
muted("bob", settings_cid, True)
settings_delivery = begin("bob")
settings_mention = chat_send("alice", settings_cid, "Still delivered", mentions=[bob["principal_id"]])
assert changes("bob", settings_delivery)["items"][0]["message_id"] == settings_mention["base"]["id"]
assert call("bob", "should-notify", settings_mention["base"]["id"])["reason"] == "muted"
call("alice", "set-member", settings_cid, bob["principal_id"], "none")
rejected("bob", "AccessDenied", "conversation-preferences", settings_cid)
rejected("bob", "AccessDenied", "set-muted", settings_cid, "1", "false")
call("alice", "set-member", settings_cid, bob["principal_id"], "member")
assert call("bob", "conversation-preferences", settings_cid)["muted"]

# Topics use the same policy; replies alone do not create explicit mentions.
settings_forum_reply = send("alice", race_id, "Forum notification")
assert call("bob", "should-notify", settings_forum_reply["base"]["id"])["notify"]
preferences("bob", "mentions")
assert call("bob", "should-notify", settings_forum_reply["base"]["id"])["reason"] == "not_mentioned"
assert call("bob", "should-notify", system[0]["base"]["id"])["reason"] == "system"

# The settings write and its private event are one transaction.
settings_before_failure = call("bob", "settings")
settings_fail_cursor = begin("bob")
sql("ALTER TABLE delivery_events ADD CONSTRAINT reject_settings CHECK(kind<>'settings_changed') NOT VALID")
rejected("bob", "Unavailable", "set-profile", str(settings_before_failure["revision"]), "Must roll back", "circle")
assert call("bob", "settings") == settings_before_failure
settings_mute_before_failure = call("bob", "conversation-preferences", settings_cid)
rejected("bob", "Unavailable", "set-muted", settings_cid, str(settings_mute_before_failure["revision"]), "false")
assert call("bob", "conversation-preferences", settings_cid) == settings_mute_before_failure
assert changes("bob", settings_fail_cursor)["items"] == []
sql("ALTER TABLE delivery_events DROP CONSTRAINT reject_settings")
settings_restart_cursor = begin("bob")
settings_persisted = preferences("bob", "all", "America/New_York", "dark")
settings_mute_persisted = call("bob", "conversation-preferences", settings_cid)
machine.succeed("systemctl restart commons-collaboration")
assert call("bob", "settings") == settings_persisted
assert call("bob", "conversation-preferences", settings_cid) == settings_mute_persisted
assert changes("bob", settings_restart_cursor)["items"][0]["kind"] == "settings_changed"
crash_cursor = begin("bob")
