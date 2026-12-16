import concurrent.futures
import http.client
import json
import shlex
import socket
import ssl
import subprocess
import time
import uuid
from pathlib import Path

import jsonschema

contract = json.loads(Path("/etc/commons-openapi.json").read_text())
assert contract == json.loads(subprocess.check_output(["commons-openapi"]))
context = ssl.create_default_context(cafile="/var/lib/commons-test/cert.pem")


def validate(value, name):
    schema = {"$ref": f"#/components/schemas/{name}", "components": contract["components"]}
    jsonschema.Draft202012Validator(schema).validate(value)


def cli(*args, user=None):
    command = ["commonsctl", *args]
    if user:
        command = ["su", "-s", "/bin/sh", user, "-c", shlex.join(command)]
    output = subprocess.check_output(command, text=True).strip()
    return json.loads(output) if output else None


def sql(query):
    command = "psql -d commons-collaboration -At -v ON_ERROR_STOP=1 -c " + shlex.quote(query)
    return subprocess.check_output(["su", "-s", "/bin/sh", "commons-collaboration", "-c", command], text=True).strip()


def request(method, path, value=None, token=None, extra=None, raw=None, upstream=False):
    connection = (http.client.HTTPConnection("127.0.0.1", 4891, timeout=20) if upstream else
                  http.client.HTTPSConnection("commons.test", 443, context=context, timeout=20))
    headers = {}
    if value is not None:
        raw = json.dumps(value).encode()
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = "Bearer " + token
    headers.update(extra or {})
    connection.request(method, path, body=raw, headers=headers)
    response = connection.getresponse()
    status = response.status
    received_headers = dict((key.lower(), value) for key, value in response.getheaders())
    payload = response.read()
    connection.close()
    assert received_headers.get("cache-control") == "no-store"
    assert "access-control-allow-origin" not in received_headers
    value = json.loads(payload) if payload else None
    if status >= 400:
        validate(value, "ErrorResponse")
    return status, value, received_headers


def op(token, kind, expected=200, **fields):
    value = {"op": kind, **fields}
    validate(value, "Operation")
    started = time.monotonic()
    status, response, _ = request("POST", "/v1/operations", value, token)
    if time.monotonic() - started > 1:
        print(f"{kind}: {time.monotonic() - started:.2f}s, HTTP {status}", flush=True)
    assert status == expected, (kind, status, response)
    if status == 200:
        validate(response, "OperationResponse")
        assert response["op"] == kind
        return response["result"]
    return response


def enroll(invite):
    value = {key: invite[key] for key in ("node_id", "community_id", "secret")}
    value["device_label"] = "TLS test client"
    validate(value, "Enrollment")
    status, session, _ = request("POST", "/v1/enroll", value)
    assert status == 200
    validate(session, "DeviceSession")
    return session


# Trust is required. No insecure TLS client mode is used by this fixture.
try:
    untrusted = http.client.HTTPSConnection("commons.test", 443, timeout=5)
    untrusted.request("GET", "/v1/node")
    raise AssertionError("self-signed certificate was unexpectedly trusted")
except ssl.SSLCertVerificationError:
    pass
finally:
    untrusted.close()
status, node, _ = request("GET", "/v1/node")
assert status == 200
validate(node, "NodeDiscovery")
assert set(node) == {"node_id", "community_id", "protocol_version", "capabilities", "limits"}
assert node["protocol_version"] == 1 and "chat" in node["capabilities"]
assert node["limits"]["max_page_size"] == 2
assert "127.0.0.1:4891" in subprocess.check_output(["ss", "-ltn"], text=True)
assert request("GET", "/v2/node")[0] == 404
assert request("PUT", "/v1/node")[0] == 405
assert request("GET", "/v1/node?token=not-a-credential")[0] == 400
assert request("GET", "/v1/node", extra={"Origin": "https://untrusted.example"})[0] == 403
assert request("GET", "/v1/node", extra={"Cookie": "session=untrusted"})[0] == 403
status, _, headers = request("POST", "/v1/operations", {"op": "whoami"}, extra={"X-Forwarded-User": "root", "X-Forwarded-For": "127.0.0.1"})
assert status == 401 and headers["www-authenticate"].startswith("Bearer")
channel = cli("create-channel", "Network chat", user="alice")
space = cli("create-space", "Network forum", user="alice")
private = cli("create-channel", "Private local content", user="alice")
invite = cli("issue-invite", "--scope", channel["id"], "--scope", space["id"])
first = enroll(invite)
second = enroll(cli("issue-invite", "--scope", channel["id"], "--scope", space["id"]))
a, b = first["secret"], second["secret"]
identity = op(a, "whoami")
assert identity["principal_id"] == first["principal_id"] and set(identity) == {"principal_id", "kind", "display_name", "avatar"}
assert identity["kind"] == "human"
for invalid in [{"op": "whoami", "uid": 0}, {"op": "issue_invite"}, {"op": "settings", "principal_id": second["principal_id"]}]:
    assert request("POST", "/v1/operations", invalid, a)[0] == 400
assert request("POST", "/v1/operations", raw=b"{}", token=a)[0] == 415
assert request("POST", "/v1/operations", raw=b"{", token=a, extra={"Content-Type": "application/json"})[0] == 400
assert request("POST", "/v1/operations", raw=b"x" * 5000, token=a, extra={"Content-Type": "application/json"})[0] == 413
assert request("POST", "/v1/operations", raw=b"x" * 5000, token=a, extra={"Content-Type": "application/json"}, upstream=True)[0] == 413
op(a, "chats", cursor="", limit=3, expected=400)
assert len(op(a, "chats", cursor="", limit=1)["items"]) == 1
assert op(a, "spaces", cursor="", limit=1)["items"][0]["id"] == space["id"]
op(a, "conversation", id=private["id"], expected=403)
cursor = op(b, "begin")
key = str(uuid.uuid4())
send = dict(id=channel["id"], key=key, text="Across HTTPS", reply="", chat=True, mentions=[second["principal_id"]])
sent = op(a, "send", **send)
assert op(a, "send", **send)["base"]["id"] == sent["base"]["id"]
assert op(b, "message", id=sent["base"]["id"])["base"]["author_id"] == first["principal_id"]
assert op(b, "changes", cursor=cursor, limit=1)["items"]
assert op(b, "messages", id=channel["id"], cursor="", limit=1)["items"]
assert op(b, "notifications", id=channel["id"])
assert op(b, "should_notify", id=sent["base"]["id"])
read = op(b, "read", id=channel["id"], position=sent["base"]["position"])
assert op(b, "read_position", id=channel["id"]) == read
prefs = op(b, "conversation_preferences", id=channel["id"])
assert op(b, "mute", id=channel["id"], revision=prefs["revision"], muted=True)["muted"]
settings = op(a, "settings")
updated = op(a, "save_profile", revision=settings["revision"], name="Remote member", avatar="square")
op(a, "save_profile", revision=settings["revision"], name="Stale", avatar="circle", expected=409)
op(a, "save_preferences", revision=updated["revision"], timezone="UTC", theme="dark", level="mentions")
assert op(b, "profile", id=first["principal_id"])["display_name"] == "Remote member"
assert op(a, "options")
assert "timezones" in node["capabilities"]
zones = op(a, "timezones", search="new_york")
assert "America/New_York" in zones and all("new_york" in zone.lower() for zone in zones)
assert request("POST", "/v1/operations", {"op":"timezones", "search":""})[0] == 401
assert op(a, "timezones", search="%") == []
assert op(a, "timezones", search="not-a-timezone") == []
assert len(op(a, "timezones", search="")) == 50
op(a, "timezones", search="x" * 101, expected=400)
op(a, "presence", id=channel["id"], present=True)
op(a, "typing", id=channel["id"], typing=True)
assert op(b, "activity", id=channel["id"], cursor="", limit=1)["items"][0]["typing"]
opened = op(a, "open_topic", space=space["id"], title="Remote forum", text="Opening", key=str(uuid.uuid4()))
topic = opened["topic"]["conversation"]["id"]
assert op(b, "topics", space=space["id"], state="", cursor="", limit=1)["items"]
op(b, "send", id=topic, key=str(uuid.uuid4()), text="Forum reply", reply="", chat=False, mentions=[])
owned = op(a, "create_space", title="Owned remotely")
owned_topic = op(a, "open_topic", space=owned["id"], title="Owned", text="Opening", key=str(uuid.uuid4()))
tid = owned_topic["topic"]["conversation"]["id"]
renamed = op(a, "rename_topic", id=tid, revision=owned_topic["topic"]["revision"], title="Renamed")
op(a, "close", id=tid, revision=renamed["revision"], closed=True)
op(a, "send", id=tid, key=str(uuid.uuid4()), text="Closed", reply="", chat=False, mentions=[], expected=409)
owned_channel = op(a, "create_channel", title="Remote-owned chat")
op(a, "set_member", scope=owned_channel["id"], id=second["principal_id"], role="member")
assert op(b, "conversation", id=owned_channel["id"])
edited = op(a, "edit", id=sent["base"]["id"], revision=sent["base"]["revision"], text="Edited over TLS")
assert op(a, "hide", id=sent["base"]["id"], revision=edited["base"]["revision"])["base"]["hidden"]

# Positional windows honor the HTTP ceiling and ordinary permissions.
assert "message_windows" in node["capabilities"]
for index in range(3):
    op(a, "send", id=channel["id"], key=str(uuid.uuid4()), text="Window " + str(index), reply="", chat=True, mentions=[])
window = op(b, "message_window", id=channel["id"], direction="latest", anchor=0)
assert len(window["items"]) == 2 and window["has_older"] and not window["has_newer"]
older = op(b, "message_window", id=channel["id"], direction="before", anchor=window["items"][0]["base"]["position"])
assert older["has_newer"] and len(older["items"]) == 2
first_window = op(b, "message_window", id=channel["id"], direction="after", anchor=0)
assert first_window["items"][0]["base"]["hidden"] and not first_window["items"][0]["payload_json"]
assert op(b, "read_position", id=channel["id"]) == read
op(b, "message_window", id=private["id"], direction="latest", anchor=0, expected=403)
op(b, "message_window", id=channel["id"], direction="latest", anchor=1, expected=400)

# A delayed real insert hits the HTTP deadline. Retry uses the original key.
sql("CREATE FUNCTION gateway_delay() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.payload->>'text'='Delayed HTTP send' THEN PERFORM pg_sleep(11); END IF; RETURN NEW; END $$; CREATE TRIGGER gateway_delay BEFORE INSERT ON messages FOR EACH ROW EXECUTE FUNCTION gateway_delay()")
delayed = dict(id=channel["id"], key=str(uuid.uuid4()), text="Delayed HTTP send", reply="", chat=True, mentions=[])
with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
    pending = pool.submit(op, a, "send", expected=504, **delayed)
    deadline = time.monotonic() + 5
    while sql("SELECT count(*) FROM pg_stat_activity WHERE datname='commons-collaboration' AND wait_event='PgSleep'") == "0":
        assert time.monotonic() < deadline
        time.sleep(0.02)
    queued = pool.submit(request, "GET", "/v1/node")
    # Two requests occupy permits. The third must not join the queue.
    time.sleep(0.1)
    assert request("GET", "/v1/node")[0] == 503
    assert pending.result()["code"] == "timeout"
    assert queued.result()[0] in (200, 504)
sql("DROP TRIGGER gateway_delay ON messages; DROP FUNCTION gateway_delay()")
accepted = op(a, "send", **delayed)
assert op(a, "send", **delayed)["base"]["id"] == accepted["base"]["id"]
assert sql("SELECT count(*) FROM messages WHERE payload->>'text'='Delayed HTTP send'") == "1"
cli("set-member", channel["id"], second["principal_id"], "none", user="alice")
op(b, "message", id=accepted["base"]["id"], expected=403)
op(b, "message_window", id=channel["id"], direction="latest", anchor=0, expected=403)
subprocess.check_call(["systemctl", "restart", "commons-collaboration"])
assert op(a, "settings")["theme"] == "dark"
assert request("DELETE", "/v1/session", token=a)[0] == 204
op(a, "whoami", expected=401)
cli("disable-user", second["principal_id"])
op(b, "whoami", expected=401)

# An accepted connection with no headers cannot occupy its slot indefinitely.
with socket.create_connection(("127.0.0.1", 4891), timeout=5) as idle:
    time.sleep(11)
    assert idle.recv(4096) == b""

# Fixed-window limits are global, not bypassable with forwarded client headers.
for _ in range(9):
    status, _, headers = request("POST", "/v1/enroll", {"invalid": True})
    if status == 429:
        assert headers["retry-after"] == "60"
        break
else:
    raise AssertionError("enrollment rate limit not enforced")
for _ in range(201):
    status, _, headers = request("GET", "/v1/node", extra={"X-Forwarded-For": str(uuid.uuid4())})
    if status == 429:
        assert headers["retry-after"] == "60"
        break
else:
    raise AssertionError("node rate limit not enforced")
logs = subprocess.check_output(["journalctl", "-u", "commons-collaboration", "-u", "nginx", "--no-pager"], text=True)
assert all(secret not in logs for secret in [a, b, invite["secret"]])
assert "Across HTTPS" not in logs and "Delayed HTTP send" not in logs
print("HTTPS contract, sessions, permissions, limits, timeout/retry and redacted logs passed")
