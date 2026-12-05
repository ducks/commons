import json
import tempfile
from pathlib import Path
import shlex
import uuid

transfer = tempfile.TemporaryDirectory()
transfer_path = Path(transfer.name)
start_all()
for node in (source, restored, incompatible):
    node.wait_for_unit('postgresql-setup.service')

def sql(node, statement):
    return node.succeed('runuser -u commons-collaboration -- psql -X -At -v ON_ERROR_STOP=1 -d commons-collaboration -c ' + shlex.quote(statement)).strip()

def cli(node, *args, user=None):
    command = ['commonsctl', *args]
    if user:
        command = ['runuser', '-u', user, '--', *command]
    output = node.succeed(shlex.join(command)).strip()
    return json.loads(output) if output else None

alice = cli(source, 'bind-user', 'alice')
bob = cli(source, 'bind-user', 'bob')
identity = cli(source, 'node-identity')
settings = cli(source, 'set-preferences', '1', 'America/Los_Angeles', 'dark', 'mentions', user='alice')
channel = cli(source, 'create-channel', 'Recovery workshop', user='alice')
cli(source, 'set-member', channel['id'], bob['principal_id'], 'member', user='alice')
# Do not pass message content or bearer credentials through driver command logs.
source.succeed("umask 077; runuser -u alice -- commonsctl send " + channel['id'] + " \"$(printf 'recovery-%s' private-body)\" --request-key " + str(uuid.uuid4()) + " > /tmp/sent.json")
source.succeed('umask 077; commonsctl issue-invite --scope ' + channel['id'] + ' > /tmp/invite.json')
# Include a formerly valid device session without exposing its secret to logs.
sql(source, "INSERT INTO principals(id,kind,identity_mode,enabled) VALUES ('00000000-0000-0000-0000-000000000099','human','remote',TRUE); INSERT INTO remote_sessions(id,principal_id,secret_hash,device_label,expires_at) VALUES ('00000000-0000-0000-0000-000000000098','00000000-0000-0000-0000-000000000099',decode(repeat('ab',32),'hex'),'restore fixture',clock_timestamp()+interval '1 day')")
fingerprint_query = "SELECT md5(string_agg(row_to_json(m)::text, '' ORDER BY id)) FROM messages m"
fingerprint = sql(source, fingerprint_query)
source.succeed('/etc/commons-recovery/scripts/backup-collaboration /tmp/community.dump')
source.fail('/etc/commons-recovery/scripts/backup-collaboration /tmp/community.dump')
assert source.succeed('stat -c %a /tmp/community.dump').strip() == '600'
source.copy_from_machine('/tmp/community.dump', str(transfer_path))
# Transfer stays inside the disposable test's shared directory; remove the archive from artifacts.
archive = transfer_path / 'community.dump'
for node in (restored, incompatible):
    node.copy_from_host(str(archive), '/tmp/community.dump')
archive.unlink()
# Source-only writes prove the restored snapshot, not the live database, is used.
cli(source, 'create-channel', 'After backup', user='alice')
restored.succeed('/etc/commons-recovery/scripts/restore-collaboration /tmp/community.dump')
restored.succeed('systemctl start commons-collaboration')
restored.fail('systemctl is-active commons-collaboration')
assert sql(restored, "SELECT count(*) FROM principals WHERE identity_mode='local' AND enabled") == '0'
assert sql(restored, 'SELECT count(*) FROM remote_sessions WHERE NOT revoked') == '0'
assert sql(restored, 'SELECT count(*) FROM remote_invites WHERE NOT revoked') == '0'
assert sql(restored, 'SELECT count(*) FROM messages') == '1'
assert sql(restored, fingerprint_query) == fingerprint
assert sql(restored, 'SELECT count(*) FROM conversations') == '1'
restored.shutdown()
restored.start()
restored.wait_for_unit('postgresql-setup.service')
restored.succeed('systemctl start commons-collaboration')
restored.fail('systemctl is-active commons-collaboration')
restored.succeed('rm /var/lib/commons-recovery/offline')
restored.succeed('systemctl start commons-collaboration.service')
assert cli(restored, 'node-identity') == identity
restored.fail('runuser -u alice -- commonsctl whoami')
restored.fail('runuser -u bob -- commonsctl whoami')
restored.fail('runuser -u reused -- commonsctl whoami')
# An incorrect expected old UID is rejected. Explicit reconciliation preserves identity.
restored.fail('commonsctl rebind-user ' + alice['principal_id'] + ' alice 9999')
assert cli(restored, 'rebind-user', alice['principal_id'], 'alice', '1100')['principal_id'] == alice['principal_id']
assert cli(restored, 'whoami', user='alice')['principal_id'] == alice['principal_id']
assert cli(restored, 'settings', user='alice') == settings
restored.fail('runuser -u bob -- commonsctl whoami')
restored.fail('runuser -u reused -- commonsctl whoami')
restored.fail('/etc/commons-recovery/scripts/restore-collaboration /tmp/community.dump')
assert sql(restored, 'SELECT count(*) FROM messages') == '1'
assert sql(restored, fingerprint_query) == fingerprint
restored.succeed('rm /var/lib/commons-recovery/offline')
restored.shutdown()
restored.start()
restored.wait_for_unit('postgresql-setup.service')
assert cli(restored, 'node-identity') == identity
assert cli(restored, 'whoami', user='alice')['principal_id'] == alice['principal_id']
assert cli(restored, 'settings', user='alice') == settings
restored.fail('runuser -u bob -- commonsctl whoami')
restored.fail('runuser -u reused -- commonsctl whoami')
# An unsupported archive must roll back the entire restore, not leave live old sessions.
source.succeed('install -d -m 700 /var/lib/commons-recovery; touch /var/lib/commons-recovery/offline; systemctl stop commons-collaboration.service')
sql(source, 'UPDATE commons_schema SET version=999')
source.succeed('/etc/commons-recovery/scripts/backup-collaboration /tmp/future.dump')
source.copy_from_machine('/tmp/future.dump', str(transfer_path))
future = transfer_path / 'future.dump'
incompatible.copy_from_host(str(future), '/tmp/future.dump')
future.unlink()
incompatible.fail('/etc/commons-recovery/scripts/restore-collaboration /tmp/future.dump')
assert sql(incompatible, "SELECT count(*) FROM information_schema.tables WHERE table_schema='public'") == '0'
incompatible.succeed('systemctl start commons-collaboration')
incompatible.fail('systemctl is-active commons-collaboration')
# Routine service logs contain neither the private message nor invitation secret.
probe = "import json, subprocess; logs=subprocess.check_output(['journalctl','-u','commons-collaboration','--no-pager'],text=True); secret=json.load(open('/tmp/invite.json'))['secret']; assert secret not in logs; assert 'recovery-private-body' not in logs"
source.succeed('python3 -c ' + shlex.quote(probe))

transfer.cleanup()
