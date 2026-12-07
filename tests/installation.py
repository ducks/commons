import json
import shlex
import tempfile
import uuid
from pathlib import Path

start_all()
acme.wait_for_unit('pebble.service')
community.wait_for_unit('commons-collaboration.service')
community.wait_for_unit('nginx.service')
community.wait_until_succeeds("openssl x509 -in /var/lib/acme/community.test/cert.pem -noout -issuer | grep -i pebble", timeout=180)

# Pebble generates its issuing root at runtime. Trust it only in this test client.
desktop.succeed('curl --fail https://acme.test:15000/roots/0 > /tmp/installation-trust.pem')
discovery = 'curl --fail --cacert /tmp/installation-trust.pem https://community.test/v1/node'
desktop.wait_until_succeeds(discovery)
identity = json.loads(desktop.succeed(discovery))
assert desktop.succeed("curl -s -o /dev/null -w '%{http_code}' http://community.test/v1/node").strip() in ('301', '308')
desktop.fail('curl --connect-timeout 3 http://community.test:4891/v1/node')
desktop.fail('curl --connect-timeout 3 http://community.test:5432/')
desktop.fail('systemctl cat commons-collaboration.service')
community.fail('getent passwd member')
community.succeed("test $(stat -c '%a' /var/lib/acme/community.test/key.pem) = 640")
community.fail('runuser -u operator -- cat /var/lib/acme/community.test/key.pem')

def cli(*args, operator=False):
    command = ['commonsctl', *args]
    if operator:
        command = ['runuser', '-u', 'operator', '--', *command]
    output = community.succeed(shlex.join(command)).strip()
    return json.loads(output) if output else None

def client(op, **fields):
    desktop.succeed('PYTHONPATH=/etc python3 /etc/showcase-client.py ' + shlex.quote(json.dumps({'op': op, **fields})), timeout=90)

bound = cli('bind-user', 'operator')
assert cli('bind-user', 'operator') == bound
channel = cli('create-channel', 'Workshop', operator=True)
space = cli('create-space', 'Ideas', operator=True)
community.succeed('umask 077; commonsctl issue-invite --scope ' + channel['id'] + ' --scope ' + space['id'] + ' > /root/invite.json')
with tempfile.TemporaryDirectory() as folder:
    community.copy_from_machine('/root/invite.json', folder)
    desktop.copy_from_host(str(Path(folder) / 'invite.json'), '/tmp/showcase-invite.json')
community.succeed('rm /root/invite.json')
desktop.succeed('systemctl start desktop-member')
desktop.wait_for_open_port(4445)
client('start')
client('join', address='https://community.test', name='Member')
client('field', label='Message', value='Joined a freshly installed community')
client('click', text='Send message')
client('has', text='Joined a freshly installed community')
assert 'Joined a freshly installed community' in json.dumps(cli('messages', channel['id'], operator=True))
cli('chat-send', channel['id'], 'Reply from the server operator', '--request-key', str(uuid.uuid4()), operator=True)
client('has', text='Reply from the server operator')
client('screenshot', name='installation-chat')
client('click', text='Forum')
client('click', text='Ideas')
client('click', text='New topic')
client('field', label='Topic title', value='First installation')
client('field', label='Opening message', value='A discussion on the installed server')
client('click', text='Create topic')
client('has', text='A discussion on the installed server')
client('screenshot', name='installation-forum')

# Exercise actual certificate renewal and nginx reload while retaining identity.
old_cert = community.succeed('sha256sum /var/lib/acme/community.test/cert.pem')
community.succeed('systemctl start acme-order-renew-community.test.service', timeout=180)
assert community.succeed('sha256sum /var/lib/acme/community.test/cert.pem') != old_cert
fingerprint = community.succeed('openssl x509 -in /var/lib/acme/community.test/cert.pem -noout -fingerprint -sha256').strip()
desktop.wait_until_succeeds(
    'test "$(openssl s_client -connect community.test:443 -servername community.test '
    '-CAfile /tmp/installation-trust.pem -verify_return_error </dev/null 2>/dev/null '
    '| openssl x509 -noout -fingerprint -sha256)" = ' + shlex.quote(fingerprint)
)
desktop.wait_until_succeeds(discovery)
assert json.loads(desktop.succeed(discovery)) == identity

community.shutdown()
client('has', text='Disconnected. Private views were cleared')
community.start()
community.wait_for_unit('commons-collaboration.service')
community.wait_for_unit('nginx.service')
desktop.wait_until_succeeds(discovery)
assert json.loads(desktop.succeed(discovery)) == identity
client('click', text='Reconnect')
client('click', text='Chat')
client('click', text='# Workshop')
client('has', text='Joined a freshly installed community')
client('has', text='Reply from the server operator')
assert cli('bind-user', 'operator') == bound
client('screenshot', name='installation-reconnected')
desktop.copy_from_machine('/tmp/commons-screenshots')
