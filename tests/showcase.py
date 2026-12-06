import json
import os
import shlex
import tempfile
import time
from pathlib import Path

mode = os.environ.get('COMMONS_SHOWCASE_MODE', 'test')
assert mode in ('test', 'guided', 'auto')

def stage(text):
    print('\nCOMMONS DEMO: ' + text, flush=True)
    if mode == 'guided':
        print('Press Enter to continue...', flush=True)
        input()
    elif mode == 'auto':
        time.sleep(3)

def cli(*args, operator=False):
    command = ['commonsctl', *args]
    if operator:
        command = ['runuser', '-u', 'operator', '--', *command]
    value = alice.succeed(shlex.join(command)).strip()
    return json.loads(value) if value else None

def client(machine, op, **fields):
    machine.succeed('PYTHONPATH=/etc python3 /etc/showcase-client.py ' + shlex.quote(json.dumps({'op': op, **fields})), timeout=90)

def capture(name):
    alice.screenshot(name + '-alice')
    bob.screenshot(name + '-bob')

stage('Boot two Linux machines. Alice hosts the community; Bob is a separate client.')
start_all()
alice.wait_for_unit('commons-collaboration.service')
alice.wait_for_unit('nginx.service')
for machine in (alice, bob):
    machine.wait_for_unit('display-manager.service')
    machine.wait_for_open_port(4445)
    client(machine, 'start')
bob.fail('systemctl cat commons-collaboration.service')
alice.fail('getent passwd bob')
cli('bind-user', 'operator')
channel = cli('create-channel', 'Workshop', operator=True)
space = cli('create-space', 'Ideas', operator=True)
capture('01-linux-desktops')

stage('Join both desktops through HTTPS with separate invitations and device credentials.')
for machine, name in ((alice, 'Alice'), (bob, 'Bob')):
    alice.succeed('umask 077; commonsctl issue-invite --scope ' + channel['id'] + ' --scope ' + space['id'] + ' > /tmp/showcase-invite.json')
    if machine is bob:
        with tempfile.TemporaryDirectory() as folder:
            alice.copy_from_machine('/tmp/showcase-invite.json', folder)
            bob.copy_from_host(str(Path(folder) / 'showcase-invite.json'), '/tmp/showcase-invite.json')
        alice.succeed('rm /tmp/showcase-invite.json')
    client(machine, 'join', name=name)
capture('02-joined')

stage('Send from Alice, then reply from Bob. Both native windows receive the messages.')
for machine, message in ((alice, 'Hello Bob, this is Alice on the community machine.'), (bob, 'Hi Alice! This reply came from a different Linux VM.')):
    client(machine, 'field', label='Message', value=message)
    client(machine, 'click', text='Send message')
    for peer in (alice, bob):
        client(peer, 'has', text=message)
capture('03-network-chat')

stage('Create a forum discussion on Alice and reply from Bob using the same community.')
for machine in (alice, bob):
    client(machine, 'click', text='Forum')
    client(machine, 'click', text='Ideas')
client(alice, 'click', text='New topic')
client(alice, 'field', label='Topic title', value='A community across machines')
client(alice, 'field', label='Opening message', value='Chat for quick exchanges, forums for ideas worth keeping.')
client(alice, 'click', text='Create topic')
client(bob, 'click', text='A community across machines')
client(bob, 'field', label='Message', value='And both are backed by a real Linux service and PostgreSQL.')
client(bob, 'click', text='Send message')
client(alice, 'has', text='And both are backed by a real Linux service and PostgreSQL.')
capture('04-network-forum')

stage('Pause the systemd service on Alice. Both clients must disconnect and clear private views.')
alice.succeed('install -d -m 700 /var/lib/commons-recovery; touch /var/lib/commons-recovery/offline; systemctl stop commons-collaboration')
for machine in (alice, bob):
    client(machine, 'has', text='Disconnected. Private views were cleared')
    client(machine, 'absent', text='And both are backed by a real Linux service and PostgreSQL.')
capture('05-service-offline')

stage('Restart the service. Reconnect both machines to their existing sessions and content.')
alice.succeed('rm /var/lib/commons-recovery/offline; systemctl start commons-collaboration')
for machine in (alice, bob):
    client(machine, 'click', text='Reconnect')
    client(machine, 'click', text='Chat')
    client(machine, 'click', text='# Workshop')
    client(machine, 'has', text='Hi Alice! This reply came from a different Linux VM.')
capture('06-reconnected')

# Verify separate remote principals; both desktops happen to have the same Linux UID.
count = alice.succeed("runuser -u commons-collaboration -- psql -X -At -d commons-collaboration -c \"SELECT count(*) FROM principals WHERE identity_mode='remote' AND linux_uid IS NULL\"").strip()
assert count == '2'
if mode != 'test':
    print('\nBoth VMs are ready for hands-on use. Closing this session stops both machines.', flush=True)
    print('Press Enter when you are finished to shut down the demo...', flush=True)
    input()
