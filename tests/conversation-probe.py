"""Hold one real system-bus connection across membership revocation."""
from pathlib import Path
import sys
import time
import dbus

conversation, space = sys.argv[1:]
proxy = dbus.Interface(
    dbus.SystemBus().get_object("org.commons.Collaboration", "/org/commons/Collaboration"),
    "org.commons.Collaboration1",
)
proxy.GetConversation(conversation)
Path("/tmp/conversation-probe/ready").touch()
deadline = time.monotonic() + 120
while not Path("/tmp/conversation-probe/revoked").exists():
    if time.monotonic() > deadline:
        raise RuntimeError("test never revoked membership")
    time.sleep(0.1)
for method, args in (
    (proxy.GetConversation, (conversation,)),
    (proxy.CreateTopic, (space, "must be rejected")),
):
    try:
        method(*args)
    except dbus.DBusException as error:
        assert error.get_dbus_name() == "org.commons.Collaboration.Error.AccessDenied", error
    else:
        raise AssertionError("revoked client retained access")
Path("/tmp/conversation-probe/passed").touch()
