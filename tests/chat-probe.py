import os
from pathlib import Path
import signal
import sys
import dbus

bus = dbus.SystemBus()
service = dbus.Interface(bus.get_object("org.commons.Collaboration", "/org/commons/Collaboration"), "org.commons.Collaboration1")
service.SetPresence(sys.argv[1], True)
Path("/tmp/chat-client/pid").write_text(str(os.getpid()))
signal.pause()
