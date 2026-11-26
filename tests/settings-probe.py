"""Malformed settings calls must not accept identity or privilege fields."""
import sys
import dbus

proxy = dbus.Interface(
    dbus.SystemBus().get_object("org.commons.Collaboration", "/org/commons/Collaboration", introspect=False),
    "org.commons.Collaboration1",
)
other = sys.argv[1]
for method, args in (
    (proxy.GetOwnSettings, (other,)),
    (proxy.UpdateOwnProfile, ((dbus.UInt64(2), "Spoof", "circle"), other)),
    (proxy.UpdateOwnProfile, ((dbus.UInt64(2), "Spoof", "circle", other, dbus.UInt32(1101), "system"),)),
    (proxy.UpdateOwnPreferences, ((dbus.UInt64(2), "UTC", "dark", "all", "root"),)),
):
    try:
        method(*args)
    except dbus.DBusException:
        pass
    else:
        raise AssertionError("malformed mutation succeeded: " + str(method))
