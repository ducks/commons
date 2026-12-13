"""Control the fixture user’s real Secret Service without logging credentials."""
import subprocess
import shlex
import os
import re
import signal
import time
from pathlib import Path

def session_command(*args, input=None):
    address = Path('/run/commons-test-alice/bus-address').read_text().strip()
    command = shlex.join(['env', 'DBUS_SESSION_BUS_ADDRESS=' + address, 'XDG_RUNTIME_DIR=/run/commons-test-alice', 'GNOME_KEYRING_CONTROL=/run/commons-test-alice/keyring', *args])
    return subprocess.run(['su', '-s', '/bin/sh', 'alice', '-c', command], input=input, stdout=subprocess.PIPE if input is None else subprocess.DEVNULL, stderr=subprocess.PIPE if input is None else subprocess.DEVNULL, text=True, timeout=15)

def keyring_secret(id):
    return session_command('secret-tool', 'lookup', 'application', 'org.commons.Desktop', 'connection', id).stdout.strip()

def lock_keyring():
    result = session_command('gdbus', 'call', '--session', '--dest', 'org.freedesktop.secrets', '--object-path', '/org/freedesktop/secrets', '--method', 'org.freedesktop.Secret.Service.Lock', "['/org/freedesktop/secrets/collection/login']")
    assert result.returncode == 0, result.stderr


def unlock_keyring():
    owner = session_command('gdbus', 'call', '--session', '--dest', 'org.freedesktop.DBus', '--object-path', '/org/freedesktop/DBus', '--method', 'org.freedesktop.DBus.GetConnectionUnixProcessID', 'org.freedesktop.secrets')
    if owner.returncode == 0:
        pid = int(re.search(r'uint32 (\d+)', owner.stdout).group(1))
        os.kill(pid, signal.SIGTERM)
    else:
        # The fixture daemon can already have exited while its collection was locked.
        assert 'org.freedesktop.DBus.Error.NameHasNoOwner' in owner.stderr, owner.stderr
    for attempt in range(100):
        owner = session_command('gdbus', 'call', '--session', '--dest', 'org.freedesktop.DBus', '--object-path', '/org/freedesktop/DBus', '--method', 'org.freedesktop.DBus.NameHasOwner', 'org.freedesktop.secrets')
        assert owner.returncode == 0, owner.stderr
        if 'false' in owner.stdout: break
        time.sleep(.05)
    else: raise AssertionError('fixture keyring did not stop')
    unlocked = session_command('gnome-keyring-daemon', '--daemonize', '--unlock', '--components=secrets', '--control-directory=/run/commons-test-alice/keyring', input='fixture-password')
    assert unlocked.returncode == 0, unlocked.stderr
    for attempt in range(100):
        ready = session_command('gdbus', 'call', '--session', '--dest', 'org.freedesktop.secrets', '--object-path', '/org/freedesktop/secrets/collection/login', '--method', 'org.freedesktop.DBus.Properties.Get', 'org.freedesktop.Secret.Collection', 'Locked')
        if ready.returncode == 0 and 'false' in ready.stdout: break
        time.sleep(.05)
    else: raise AssertionError('fixture keyring collection did not become unlocked')
