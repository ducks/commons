"""Packaged native desktop against two HTTPS communities and Secret Service."""
import json
import uuid
import time
from pathlib import Path

seed = json.loads(Path('/tmp/connections-seed.json').read_text())

from native_desktop import Desktop

from native_keyring import keyring_secret, lock_keyring, unlock_keyring

app = Desktop()
app.has('Welcome to Commons')
assert 'This computer' not in app.js('return document.body.innerText')
app.screenshot('first-run-welcome')
app.call('POST', '/window/rect', {'width':560,'height':760})
app.wait('window.innerWidth < 700')
time.sleep(.4)
assert app.js('return document.documentElement.scrollWidth <= window.innerWidth + 1'), app.js("return {width:innerWidth,scroll:document.documentElement.scrollWidth,overflow:Array.from(document.querySelectorAll('*')).filter(e=>e.getBoundingClientRect().right>innerWidth+1).map(e=>({tag:e.tagName,cls:e.className,right:e.getBoundingClientRect().right}))}")
app.js("Array.from(document.querySelectorAll('button')).find(b=>b.textContent==='Join a community').focus()")
assert app.js("return document.activeElement.textContent === 'Join a community'")
app.screenshot('first-run-welcome-narrow')
app.call('POST', '/window/rect', {'width':1100,'height':970})
app.wait('window.innerWidth >= 1000')
for text in ['{}', 'x' * 4097]:
    result = app.manage('inspect_invitation', text=text)
    assert result['error']['code'] == 'InvalidInput', result
wrong = dict(seed['alpha']['desktop_invite'], node_id=str(uuid.uuid4()))
assert app.manage('inspect_invitation', text=json.dumps(wrong))['error']['code'] == 'IdentityMismatch'
for address in ['http://alpha', 'https://alpha:444', 'https://user@alpha', 'https://alpha/?token=bad']:
    result = app.manage('inspect', address=address)
    assert not result['ok']
    if address == 'https://alpha:444': assert result['error']['code'] == 'TlsFailure'
discovered = app.manage('inspect', address='https://alpha')
assert discovered['ok'], discovered
future = app.manage('inspect', address='https://alpha:445')
assert future['error']['code'] == 'ProtocolMismatch', future
invitation = seed['alpha']['desktop_invite']
interrupted = app.manage('join', address='https://alpha:446', node_id=invitation['node_id'], community_id=invitation['community_id'], invite=invitation['secret'], device_label='interrupted', remember=False)
assert interrupted['error']['code'] == 'EnrollmentUncertain', interrupted
assert app.manage('list')['data'] == []
for name in ('alpha', 'beta'):
    app.click('Add community')
    if name == 'alpha':
        app.field('Private invitation', json.dumps(seed[name]['desktop_invite']))
        app.click('Review invitation')
        app.has('You are joining')
        app.screenshot('first-run-invitation')
    else:
        app.field('Community address', 'https://' + name)
        app.click('Inspect community')
        app.has('You are joining')
        assert seed[name]['invite']['node_id'] in app.js('return document.body.textContent')
        app.field('Invitation secret', seed[name]['invite']['secret'])
    app.field('Device name', name + ' desktop fixture')
    if name == 'beta':
        lock_keyring()
        app.click('Accept identity and join')
        app.has('Unlock your Linux keyring')
        assert len(app.manage('list')['data']) == 1
        app.js("document.querySelector('.remember input').click()")
    app.click('Accept identity and join')
    app.has('You’re in')
    app.screenshot('first-run-profile-' + name)
    if name == 'alpha':
        app.field('Display name', 'First arrival')
        app.click('Save name and continue')
    else:
        app.click('Skip for now')
    app.click('# ' + name + ' workshop')
    if name == 'alpha':
        account = app.manage('list')['data'][0]['id']
        assert app.operation(account, 'settings')['data']['profile']['display_name'] == 'First arrival'
    app.field('Message', 'Native HTTPS message for ' + name)
    app.click('Send message')
    app.has('Message saved.')
    app.has('Native HTTPS message for ' + name)
    if name == 'beta':
        app.click('Community settings')
        app.has('Session-only')
        app.click('Back to community')
        unlock_keyring()
        app.click('Community settings')
        app.click('Save session')
        app.has('Saved in Linux keyring')
        app.click('Back to community')
duplicate = seed['alpha']['desktop_invite']
assert app.manage('join', address='https://alpha', node_id=duplicate['node_id'], community_id=duplicate['community_id'], invite=duplicate['secret'], device_label='duplicate', remember=False)['error']['code'] == 'Conflict'
connections = app.manage('list')['data']
assert len(connections) == 2
assert all(set(c) == {'id','origin','label','node_id','community_id','principal_id','remembered','storage_pending','removing','credential_slot','replacement_pending','replacement_invite','replacement_slot','cleanup_slot','cleanup_revoked'} for c in connections)
ids = {c['origin'].removeprefix('https://'):c['id'] for c in connections}
app.click('alpha')
app.field('Message', 'Unsent alpha draft')
app.click('beta')
app.has('Native HTTPS message for beta')
assert app.js("return Array.from(document.querySelectorAll('textarea')).find(e=>e.offsetParent!==null).value") == ''
app.field('Message', 'Unsent beta draft')
app.click('alpha')
app.has('Native HTTPS message for alpha')
assert app.js("return Array.from(document.querySelectorAll('textarea')).find(e=>e.offsetParent!==null).value") == 'Unsent alpha draft'
assert 'Native HTTPS message for beta' not in app.js('return document.body.innerText')
app.screenshot('two-community-chat')
app.click('Community settings')
app.field('Local community label', 'Alpha workshop')
app.click('Save label')
app.wait("document.querySelector('.communities [aria-current=page]').textContent.includes('Alpha workshop')")
app.screenshot('community-settings')
app.click('Back to community')
app.wait("document.querySelector('.communities [aria-current=page]').textContent.includes('Alpha workshop')")
app.click('Settings')
app.field('Display name', 'Alpha remote member')
app.click('Save profile')
app.has('Profile saved.')
app.click('Forum')
app.click('alpha discussions')
app.click('New topic')
app.field('Topic title', 'Networked community discussion')
app.field('Opening message', 'Written from another machine')
app.click('Create topic')
app.has('Written from another machine')
app.screenshot('remote-forum')
app.click('beta')
app.click('Alpha workshop')
app.has('Written from another machine')
app.click('Back to topics')
app.has('Networked community discussion')
assert app.operation(ids['beta'], 'settings')['data']['profile']['display_name'] != 'Alpha remote member'
app.close()
app = Desktop()
assert app.js("return document.querySelector('.communities [aria-current=page]').textContent").strip().startswith('Alpha workshop')
app.click('Alpha workshop')
app.has('Alpha remote member')
app.click('# alpha workshop')
app.has('Native HTTPS message for alpha')
app.click('beta')
app.click('# beta workshop')
app.has('Native HTTPS message for beta')
metadata = Path('/home/alice/.config/org.commons.Desktop/connections.json').read_text()
assert len(json.loads(metadata)) == 2 and 'secret' not in metadata and 'Unsent' not in metadata
assert not app.js('return Object.keys(localStorage).length || Object.keys(sessionStorage).length')
# Replacing a saved identity fails before using credentials, while beta remains usable.
app.close()
path = Path('/home/alice/.config/org.commons.Desktop/connections.json')
original = path.read_text()
changed = json.loads(original)
alpha = next(c for c in changed if c['origin'] == 'https://alpha')
alpha['node_id'] = str(uuid.uuid4())
alpha['id'] = ':'.join(alpha[k] for k in ('node_id', 'community_id', 'principal_id'))
path.write_text(json.dumps(changed))
app = Desktop()
assert app.js("return document.querySelector('.communities [aria-current=page]').textContent").strip().startswith('beta')
assert app.operation(alpha['id'], 'settings')['error']['code'] == 'IdentityMismatch'
app.click('Alpha workshop')
app.has('Community identity changed')
app.screenshot('recovery-identity-changed')
app.click('View connection settings')
app.has('Recover this account')
app.click('beta')
beta_settings = app.operation(ids['beta'], 'settings')
assert beta_settings['ok'], beta_settings
app.close()
path.write_text(original)
app = Desktop()
assert keyring_secret(ids['alpha'])
assert keyring_secret(ids['beta'])
app.click('Alpha workshop')
lock_keyring()
app.click('Community settings')
app.click('Remove community')
app.has('discard all its unsent drafts')
app.click('Confirm removal')
app.has('Retry removal')
assert next(c for c in app.manage('list')['data'] if c['id'] == ids['alpha'])['removing']
assert not app.operation(ids['alpha'], 'settings')['ok']
app.close()
app = Desktop()
app.click('Alpha workshop')
app.has('Retry removal')
assert app.operation(ids['beta'], 'settings')['error']['code'] == 'CredentialStorage'
# Stop desktop polling, then restart only this fixture session's keyring.
# GNOME's --replace path crashes in this fixture; a clean restart exercises recovery.
app.close()
unlock_keyring()
app = Desktop()
app.click('Alpha workshop')
app.click('Retry removal')
app.wait("!Array.from(document.querySelectorAll('.communities button')).some(b=>b.textContent.trim().startsWith('Alpha workshop'))")
assert not app.operation(ids['alpha'], 'settings')['ok']
assert not keyring_secret(ids['alpha'])
assert keyring_secret(ids['beta'])
beta_settings = app.operation(ids['beta'], 'settings')
assert beta_settings['ok'], beta_settings
app.close()
app = Desktop()
assert len(app.manage('list')['data']) == 1
app.click('beta')
app.click('# beta workshop')
app.has('Native HTTPS message for beta')
app.screenshot('saved-community-reconnected')
app.close()
print('Native two-node HTTPS join, isolated drafts, settings/forum, keyring restart, TLS rejection and removal passed', flush=True)
