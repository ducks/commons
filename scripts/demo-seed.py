"""Seed only the disposable Commons demo VM. Preserve scopes across reboots."""
import json
import os
import pwd
import subprocess
import uuid
from pathlib import Path


def call(*args, operator=False):
    command = ['commonsctl', *args]
    if operator:
        command = ['runuser', '-u', 'operator', '--', *command]
    output = subprocess.check_output(command, text=True).strip()
    return json.loads(output) if output else None


state = Path('/var/lib/commons-demo/scopes.json')
if state.exists():
    scopes = json.loads(state.read_text())
else:
    call('bind-user', 'operator')
    channel = call('create-channel', 'Workshop', operator=True)
    space = call('create-space', 'Ideas', operator=True)
    scopes = {'channel': channel['id'], 'space': space['id']}
    state.write_text(json.dumps(scopes))
call('send', scopes['channel'], 'Welcome to Commons. Join this community from the native desktop.', '--request-key', str(uuid.uuid5(uuid.NAMESPACE_URL, 'commons:demo:welcome')), operator=True)
invite = call('issue-invite', '--scope', scopes['channel'], '--scope', scopes['space'])
path = Path('/home/demo/Invitation.txt')
path.write_text(invite['secret'])
path.chmod(0o600)
user = pwd.getpwnam('demo')
os.chown(path, user.pw_uid, user.pw_gid)
