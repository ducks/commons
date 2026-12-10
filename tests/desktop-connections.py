"""Packaged native desktop against two HTTPS communities and Secret Service."""
import json
import subprocess
import shlex
import os
import re
import signal
import uuid
import time
from pathlib import Path

seed = json.loads(Path('/tmp/connections-seed.json').read_text())

from native_desktop import Desktop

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
    assert not app.manage('inspect', address=address)['ok']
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
assert all(set(c) == {'id','origin','label','node_id','community_id','principal_id','remembered','storage_pending','removing'} for c in connections)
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
