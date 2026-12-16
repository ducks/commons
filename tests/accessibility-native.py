"""Read the real AT-SPI tree, separately from DOM/ARIA assertions."""
import json
import time
from pathlib import Path
from gi.repository import Gio, GLib

session = Gio.bus_get_sync(Gio.BusType.SESSION, None)
address = session.call_sync('org.a11y.Bus', '/org/a11y/bus', 'org.a11y.Bus', 'GetAddress', None, None, Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]
bus = Gio.DBusConnection.new_for_address_sync(address, Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)


def call(name, path, interface, method, args=None):
    return bus.call_sync(name, path, interface, method, args, None, Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]


def snapshot():
    pending = [('org.a11y.atspi.Registry', '/org/a11y/atspi/accessible/root')]
    seen, nodes = set(), []
    while pending:
        name, path = pending.pop()
        if (name, path) in seen: continue
        seen.add((name, path))
        assert len(seen) <= 1500, 'Unexpectedly large accessibility tree'
        props = call(name, path, 'org.freedesktop.DBus.Properties', 'GetAll', GLib.Variant('(s)', ('org.a11y.atspi.Accessible',)))
        role = call(name, path, 'org.a11y.atspi.Accessible', 'GetRoleName')
        nodes.append({'name':props.get('Name', ''), 'role':role})
        pending.extend(call(name, path, 'org.a11y.atspi.Accessible', 'GetChildren'))
    return nodes


deadline = time.monotonic() + 20
while True:
    nodes = snapshot()
    names = {node['name'] for node in nodes}
    if {'Chat', 'Forum', 'Settings', 'Save profile', 'Save preferences'} <= names: break
    if time.monotonic() >= deadline: raise AssertionError(nodes)
    time.sleep(.25)
Path('/tmp/commons-atspi.json').write_text(json.dumps(nodes, indent=2))
print('Native AT-SPI application and settings controls exposed; human screen-reader trial remains pending')
