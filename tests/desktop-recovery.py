"""Real HTTPS pairing and keyring crash-boundary recovery in the native desktop."""
import json
import ssl
import subprocess
import time
import urllib.request
import urllib.error
from pathlib import Path
from native_desktop import Desktop
from native_keyring import keyring_secret, session_command, lock_keyring, unlock_keyring

seed = json.loads(Path('/tmp/recovery-seed.json').read_text())
path = Path('/home/alice/.config/org.commons.Desktop/connections.json')

def record():
    return next(c for c in json.loads(path.read_text()) if c['origin'] == 'https://beta')

def persist(info):
    records = json.loads(path.read_text())
    path.write_text(json.dumps([info if c['id'] == info['id'] else c for c in records]))

def http(method, route, token=None, body=None):
    headers = {'Content-Type':'application/json'}
    if token: headers['Authorization'] = 'Bearer ' + token
    request = urllib.request.Request('https://beta' + route, method=method, headers=headers, data=None if body is None else json.dumps(body).encode())
    try:
        with urllib.request.urlopen(request, timeout=20, context=ssl.create_default_context(cafile="/etc/ssl/certs/ca-certificates.crt")) as response:
            return response.status, json.loads(response.read()) if response.status != 204 else None
    except urllib.error.HTTPError as error:
        return error.code, None

def enroll(name):
    invitation = seed[name]
    status, session = http('POST', '/v1/enroll', body={k:invitation[k] for k in ('node_id','community_id','secret')} | {'device_label':'crash boundary fixture'})
    assert status == 200
    return session

def set_stage(name, store):
    session = enroll(name)
    info = record()
    info.update(replacement_pending=True, replacement_invite=seed[name]['invite_id'], replacement_slot=info['id'] + ':' + session['session_id'])
    persist(info)
    if store:
        result = session_command('secret-tool', 'store', '--label=Commons staged fixture', 'application', 'org.commons.Desktop', 'connection', info['replacement_slot'], input=session['secret'])
        assert result.returncode == 0
    return session

app = Desktop()
info = record()
id = info['id']
old_secret = keyring_secret(id)
assert old_secret
# Keep another community connected while beta fails pairing.
control = seed['control']
result = app.manage('join', address=control['origin'], node_id=control['node_id'], community_id=control['community_id'], invite=control['secret'], device_label='control', remember=True)
assert result['ok'], result.get('error')
control_id = result['data']['connection']['id']
assert app.manage('replace', id=id, text=json.dumps(control), device_label='wrong community')['error']['code'] == 'IdentityMismatch'
assert not record()['replacement_pending']
app.click('beta')
app.click('# beta workshop')
app.field('Message', 'Draft discarded only after confirmation')
app.click('Community settings')
app.field('Pairing invitation', json.dumps(seed['wrong']))
app.click('Replace device session')
app.has('discard this community’s unsent drafts')
app.click('Keep current session')
app.click('Back to community')
app.wait("Array.from(document.querySelectorAll('textarea[id^=composer-]')).some(e=>e.offsetParent!==null && e.value==='Draft discarded only after confirmation')")
app.click('Community settings')
app.field('Pairing invitation', json.dumps(seed['wrong']))
app.click('Replace device session')
app.js("Array.from(document.querySelectorAll('button')).find(b=>b.offsetParent!==null&&b.textContent==='Replace device session').focus()")
app.call('POST', '/actions', {'actions':[{'type':'key','id':'recovery-keyboard','actions':[{'type':'keyDown','value':'\ue004'},{'type':'keyUp','value':'\ue004'}]}]})
assert app.js("return document.activeElement.textContent === 'Confirm replacement'")
app.call('POST', '/actions', {'actions':[{'type':'key','id':'recovery-keyboard','actions':[{'type':'keyDown','value':'\ue007'},{'type':'keyUp','value':'\ue007'}]}]})
app.has('different account')
app.has('Pairing is incomplete')
assert app.operation(id, 'settings')['error']['code'] == 'ReplacementPending'
assert app.operation(control_id, 'settings')['ok']
assert keyring_secret(id) == old_secret
assert record()['principal_id'] == info['principal_id']
assert app.js("return document.activeElement.id === 'connection-error'")
app.screenshot('recovery-wrong-account')
app.call('POST', '/window/rect', {'width':800,'height':600})
app.js("document.querySelector('[aria-label=\"Account recovery\"]').scrollIntoView({block:'start'})")
time.sleep(.3)
assert app.js('return document.documentElement.scrollWidth <= innerWidth + 1')
app.screenshot('recovery-pending-narrow')
app.close()
app = Desktop()
app.click('beta')
app.has('Pairing is incomplete')
assert app.manage('replace', id=id, text=json.dumps(seed['wrong']), device_label='duplicate')['error']['code'] == 'EnrollmentUncertain'
# A locked keyring cannot consume a new invitation.
lock_keyring()
assert app.manage('replace', id=id, text=json.dumps(seed['replacement']), device_label='locked')['error']['code'] == 'CredentialStorage'
assert record()['replacement_invite'] == seed['wrong']['invite_id']
app.close()
unlock_keyring()
app = Desktop()
app.click('beta')
app.field('Pairing invitation', json.dumps(seed['replacement']))
app.click('Replace device session')
app.click('Confirm replacement')
app.wait("Array.from(document.querySelectorAll('button')).some(b=>b.textContent==='Back to community'&&!b.disabled)")
updated = record()
assert updated['principal_id'] == info['principal_id'] and updated['credential_slot'] != id
assert not updated['replacement_pending'] and not updated['cleanup_slot']
assert not keyring_secret(id)
assert http('POST', '/v1/operations', old_secret, {'op':'settings'})[0] == 401
assert keyring_secret(updated['credential_slot'])
assert app.js("return document.activeElement.id === 'connection-notice'")
app.click('Back to community')
app.click('# beta workshop')
app.has('Native HTTPS message for beta')
assert app.js("return Array.from(document.querySelectorAll('textarea')).find(e=>e.offsetParent!==null).value") == ''
app.screenshot('recovery-same-account')
assert http('DELETE', '/v1/session', keyring_secret(record()['credential_slot']))[0] == 204
app.has('Your session needs replacing')
assert 'Device session replaced.' not in app.js('return document.body.innerText')
assert 'preserve keys' not in app.js('return document.body.innerText')
assert app.operation(control_id, 'settings')['ok']
app.screenshot('recovery-revoked-session')
app.click('Recover account')
app.has('Recover this account')
assert app.js("return document.activeElement.id === 'connection-settings-title'")
app.close()
# Crash after keyring save but before activation: restart verifies the staged principal.
previous = keyring_secret(record()['credential_slot'])
set_stage('resume', True)
app = Desktop()
app.click('beta')
app.has('Pairing is incomplete')
app.click('Resume saved pairing')
app.wait("Array.from(document.querySelectorAll('button')).some(b=>b.textContent==='Back to community'&&!b.disabled)")
assert http('POST', '/v1/operations', previous, {'op':'settings'})[0] == 401
assert app.operation(id, 'settings')['data']['profile']['principal_id'] == info['principal_id']
app.close()
# A staged credential must prove its principal again, not merely have matching metadata.
active_slot = record()['credential_slot']
wrong_stage = set_stage('wrong_resume', True)
app = Desktop()
app.click('beta')
app.click('Resume saved pairing')
app.has('Staged credential does not identify the saved account')
assert record()['credential_slot'] == active_slot
assert app.operation(id, 'settings')['error']['code'] == 'ReplacementPending'
app.click('Clear interrupted pairing')
app.click('Confirm clear pairing')
app.has('Interrupted pairing cleared locally')
assert http('POST', '/v1/operations', wrong_stage['secret'], {'op':'settings'})[0] == 401
app.close()
# Crash before keyring save: no silent fallback to the previous credential.
lost = set_stage('missing', False)
app = Desktop()
app.click('beta')
app.click('Resume saved pairing')
app.has('staged credential is missing')
assert app.operation(id, 'settings')['error']['code'] == 'ReplacementPending'
app.click('Clear interrupted pairing')
app.click('Confirm clear pairing')
app.has('Interrupted pairing cleared locally')
assert record()['replacement_pending'] and not record()['replacement_slot']
# Operator cleanup of a session whose credential the desktop never received/saved.
assert http('DELETE', '/v1/session', lost['secret'])[0] == 204
assert app.manage('replace', id=id, text=json.dumps(seed['missing']), device_label='duplicate')['error']['code'] == 'EnrollmentUncertain'
app.field('Pairing invitation', json.dumps(seed['final']))
app.click('Replace device session')
app.click('Confirm replacement')
app.wait("Array.from(document.querySelectorAll('button')).some(b=>b.textContent==='Back to community'&&!b.disabled)")
assert app.operation(control_id, 'settings')['ok']
app.close()
# Crash after confirmed old-session revocation and keyring deletion is idempotent.
info = record()
info.update(cleanup_slot=id, cleanup_revoked=True)
persist(info)
app = Desktop()
app.click('beta')
app.click('Community settings')
app.click('Finish cleanup')
app.wait("!document.body.innerText.includes('Previous-session cleanup is incomplete')")
assert not record()['cleanup_slot']
app.screenshot('recovery-cleanup-complete')
# An interrupted original save must finish before another enrollment starts.
app.close()
pending_save = record()
pending_save.update(remembered=False, storage_pending=True)
persist(pending_save)
app = Desktop()
app.click('beta')
app.click('Community settings')
result = app.manage('replace', id=id, text=json.dumps(seed['temporary']), device_label='too soon')
assert result['error']['code'] == 'Conflict' and 'Finish saving' in result['error']['message']
app.click('Save session')
app.has('Saved in Linux keyring')
assert record()['remembered'] and not record()['storage_pending']
# The real host honors Retry-After even for manual commands and leaves beta usable.
limited = app.manage('inspect', address='https://alpha:447')
assert limited['error']['code'] == 'RateLimited' and limited['error']['retry_after_seconds'] == 2
assert app.manage('inspect', address='https://alpha:447')['error']['code'] == 'RateLimited'
assert app.operation(id, 'settings')['ok']
time.sleep(2.1)
assert app.manage('inspect', address='https://alpha:447')['error']['code'] == 'RateLimited'
journal = subprocess.check_output(['journalctl', '--no-pager', '-u', 'desktop-alice.service'], text=True)
private_values = [invitation['secret'] for invitation in seed.values()] + [old_secret, previous, lost['secret'], wrong_stage['secret'], keyring_secret(record()['credential_slot'])]
assert all(private_values)
for value in private_values:
    assert value not in path.read_text() and value not in journal
assert not app.js('return Object.keys(localStorage).length || Object.keys(sessionStorage).length')
for connection in app.manage('list')['data']:
    result = app.manage('remove', id=connection['id'])
    assert result['ok'] and result['data']['revoked']
# Temporary credentials remain usable without an unlocked keyring and never become saved.
lock_keyring()
temporary = seed['temporary']
result = app.manage('join', address=temporary['origin'], node_id=temporary['node_id'], community_id=temporary['community_id'], invite=temporary['secret'], device_label='temporary', remember=False)
assert result['ok'] and not result['data']['connection']['remembered']
result = app.manage('replace', id=id, text=json.dumps(seed['temporary_replacement']), device_label='temporary replacement')
assert result['ok'] and not result['data']['connection']['remembered']
assert json.loads(path.read_text()) == []
assert app.operation(id, 'settings')['data']['profile']['principal_id'] == info['principal_id']
result = app.manage('remove', id=id)
assert result['ok'] and result['data']['revoked']
app.close()
unlock_keyring()
print('Native same-account replacement, wrong identity, locked keyring, staged/missing credentials, crash cleanup and isolation passed', flush=True)
