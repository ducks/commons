import json
import shlex
import time

started = time.monotonic()
start_all()
community.wait_for_unit('commons-collaboration.service')
community.wait_for_unit('nginx.service')
community.succeed('commonsctl bind-user operator')

def admin(*args):
    output = community.succeed(shlex.join(['commonsctl', *args])).strip()
    return json.loads(output) if output else None

def operator(*args):
    output = community.succeed('su -s /bin/sh operator -c ' + shlex.quote(shlex.join(['commonsctl', *args]))).strip()
    return json.loads(output) if output else None

def sql(statement):
    return community.succeed('su -s /bin/sh commons-collaboration -c ' + shlex.quote(shlex.join(['psql', '-d', 'commons-collaboration', '-At', '-v', 'ON_ERROR_STOP=1', '-c', statement]))).strip()

def client(machine, op, **fields):
    value = machine.succeed('PYTHONPATH=/etc python3 /etc/network-client.py ' + shlex.quote(json.dumps({'op':op, **fields})), timeout=90).strip()
    return json.loads(value) if value else None

def service(machine, connection, operation, **fields):
    return client(machine, 'service', id=connection['id'], operation=operation, fields=fields)

def ready(machine):
    machine.wait_for_unit('desktop-member.service')
    machine.wait_for_open_port(4445, timeout=60)
    client(machine, 'start')

def reconnect(machine):
    client(machine, 'click', text='community')
    client(machine, 'click', text='Reconnect')
    client(machine, 'click', text='Chat')
    client(machine, 'click', text='# Network workshop')

channel = operator('create-channel', 'Network workshop')
space = operator('create-space', 'Network discussions')
connections = []
for machine, name in [(alice, 'Alice'), (bob, 'Bob')]:
    ready(machine)
    invite = admin('issue-invite', '--scope', channel['id'], '--scope', space['id'])
    connection = client(machine, 'join', address='https://community', node_id=invite['node_id'], secret=invite['secret'], name=name)
    connections.append(connection)
a, b = connections
assert a['principal_id'] != b['principal_id']
assert sql("SELECT count(*) FROM principals WHERE identity_mode='remote' AND account IS NULL AND linux_uid IS NULL") == '2'
community.fail('getent passwd member')
for machine, text in [(alice, 'Alice says hello across the network'), (bob, 'Bob replies from another machine')]:
    client(machine, 'field', label='Message', value=text)
    client(machine, 'click', text='Send message')
for machine in (alice, bob):
    client(machine, 'has', text='Alice says hello across the network')
    client(machine, 'has', text='Bob replies from another machine')
    client(machine, 'screenshot', name='network-chat')

# Profiles/settings are scoped to the authenticated remote principal; stale writes conflict.
settings = service(alice, a, 'settings')['data']
changed = service(alice, a, 'save_profile', revision=settings['revision'], name='Alice', avatar='diamond')
assert changed['ok']
assert service(alice, a, 'save_profile', revision=settings['revision'], name='Stale', avatar='circle')['error']['code'] == 'Conflict'
assert service(bob, b, 'settings')['data']['profile']['display_name'] != 'Alice'
client(alice, 'click', text='Forum')
client(alice, 'click', text='Network discussions')
client(alice, 'click', text='New topic')
client(alice, 'field', label='Topic title', value='A discussion between machines')
client(alice, 'field', label='Opening message', value='A durable opening from Alice')
client(alice, 'click', text='Create topic')
client(bob, 'click', text='Forum')
client(bob, 'click', text='Network discussions')
client(bob, 'click', text='A discussion between machines')
client(bob, 'field', label='Message', value='A forum reply from Bob')
client(bob, 'click', text='Send message')
client(alice, 'has', text='A forum reply from Bob')
client(bob, 'screenshot', name='network-forum')

# A real delayed insert exceeds the gateway deadline; the UI retries its original key.
client(alice, 'click', text='Chat')
client(alice, 'click', text='# Network workshop')
sql("CREATE FUNCTION network_delay() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.payload->>'text'='One uncertain network send' THEN PERFORM pg_sleep(11); END IF; RETURN NEW; END $$; CREATE TRIGGER network_delay BEFORE INSERT ON messages FOR EACH ROW EXECUTE FUNCTION network_delay()")
client(alice, 'field', label='Message', value='One uncertain network send')
client(alice, 'click', text='Send message')
client(alice, 'has', text='Disconnected. Private views were cleared')
sql('DROP TRIGGER network_delay ON messages; DROP FUNCTION network_delay()')
reconnect(alice)
client(alice, 'click', text='Retry pending action')
client(alice, 'has', text='Pending action confirmed')
assert sql("SELECT count(*) FROM messages WHERE payload->>'text'='One uncertain network send'") == '1'

# Outage and server reboot preserve sessions and node identity, but clear private views.
community.succeed('systemctl stop nginx')
client(alice, 'has', text='Disconnected. Private views were cleared')
client(bob, 'has', text='Disconnected. Private views were cleared')
client(alice, 'absent', text='Alice says hello across the network')
community.succeed('systemctl start nginx')
reconnect(alice)
reconnect(bob)
node = admin('node-identity')
community.shutdown()
community.start()
community.wait_for_unit('commons-collaboration.service')
community.wait_for_unit('nginx.service')
assert admin('node-identity') == node
# Explicitly restart native clients so reconnect is verified even if reboot was very fast.
for machine in (alice, bob):
    client(machine, 'close')
    client(machine, 'start')
    client(machine, 'click', text='community')
    client(machine, 'click', text='# Network workshop')
    client(machine, 'has', text='One uncertain network send')

# Client VM reboot also reloads the device credential from its persistent keyring.
alice.shutdown()
alice.start()
ready(alice)
client(alice, 'click', text='community')
client(alice, 'click', text='# Network workshop')
client(alice, 'has', text='Bob replies from another machine')
client(alice, 'screenshot', name='network-rebooted')

# Membership loss, device revocation and expiry fail closed, independently per participant.
operator('set-member', channel['id'], b['principal_id'], 'none')
client(bob, 'has', text='Access changed. Private views were cleared')
assert service(bob, b, 'conversation', id=channel['id'])['error']['code'] == 'AccessDenied'
assert service(alice, a, 'conversation', id=channel['id'])['ok']
session = sql("SELECT id FROM remote_sessions WHERE principal_id='" + b['principal_id'] + "' AND NOT revoked")
admin('revoke-session', session)
assert service(bob, b, 'settings')['error']['code'] == 'Unauthenticated'
sql("UPDATE remote_sessions SET expires_at=clock_timestamp()-interval '1 second' WHERE principal_id='" + a['principal_id'] + "'")
assert service(alice, a, 'settings')['error']['code'] == 'Unauthenticated'
client(alice, 'absent', text='One uncertain network send')
client(alice, 'screenshot', name='network-session-expired')

metrics: dict[str, object] = {'elapsed_seconds':round(time.monotonic()-started,2), 'configured_memory_mib':{'community':1024,'alice':4096,'bob':4096}, 'configured_vcpus_each':2, 'database_bytes':int(sql("SELECT pg_database_size('commons-collaboration')")), 'messages':int(sql('SELECT count(*) FROM messages')), 'participants':2}
for name, machine in [('community',community),('alice',alice),('bob',bob)]:
    metrics[name] = {'meminfo':machine.succeed('cat /proc/meminfo'), 'disk':machine.succeed('df -B1 /')}
community.succeed('printf %s ' + shlex.quote(json.dumps(metrics, indent=2)) + ' > /tmp/network-resources.json')
community.copy_from_machine('/tmp/network-resources.json', 'resources.json')
for name, machine in [('alice',alice),('bob',bob)]:
    machine.copy_from_machine('/tmp/commons-screenshots', name + '-screenshots')
