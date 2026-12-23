"""Drive the packaged Tauri webviews through WebKit's native W3C driver."""
import base64
import json
import os
from pathlib import Path
import subprocess
import shlex
import uuid
import time
import urllib.request
import urllib.error

seed = json.loads(Path('/tmp/desktop-seed.json').read_text())
shots = Path('/tmp/commons-screenshots')
shots.mkdir(exist_ok=True)

class Desktop:
    def __init__(self, port):
        self.url = f'http://127.0.0.1:{port}'
        self.session = ''
        result = self.call('POST', '/session', {'capabilities': {'alwaysMatch': {'webkitgtk:browserOptions': {'binary': '/run/current-system/sw/bin/commons-desktop'}}}})
        self.session = result['sessionId']
        self.wait("document.body.innerText.includes('Connected')")
        self.js("""
          const callbacks = window.__TAURI_INTERNALS__.callbacks;
          const set = callbacks.set;
          window.nativeRequestFailures = [];
          const record = function (id, callback) {
            const started = performance.now();
            return set.call(this, id, data => {
              if (data?.code && data?.message) {
                window.nativeRequestFailures.push({code:data.code, message:data.message, elapsed:performance.now()-started});
                window.nativeRequestFailures = window.nativeRequestFailures.slice(-20);
              }
              return callback(data);
            });
          };
          callbacks.set = record;
          if (callbacks.set !== record) throw new Error('Could not install native failure diagnostics');
        """)
    def call(self, method, path, data=None):
        prefix = '/session/' + self.session if self.session else ''
        req = urllib.request.Request(self.url + prefix + path, data=None if data is None else json.dumps(data).encode(), method=method, headers={'Content-Type':'application/json'})
        try:
            with urllib.request.urlopen(req, timeout=30) as response: result = json.load(response)
        except urllib.error.HTTPError as error:
            raise AssertionError(error.read().decode()) from error
        value = result.get('value')
        return value
    def js(self, script, *args): return self.call('POST', '/execute/sync', {'script':script,'args':list(args)})
    def wait(self, expression, timeout=35):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.js('return ' + expression): return
            time.sleep(.15)
        raise AssertionError(self.js('return {view:document.body.innerText, requests:window.nativeRequestFailures, focus:{tag:document.activeElement.tagName, text:document.activeElement.textContent, rect:document.activeElement.getBoundingClientRect().toJSON()}, viewport:{width:innerWidth,height:innerHeight,scroll:scrollY}}'))
    def click(self, text):
        self.wait(f"Array.from(document.querySelectorAll('button')).some(b => b.textContent.trim().startsWith( {json.dumps(text)}) && !b.disabled)")
        self.js("Array.from(document.querySelectorAll('button')).find(b => b.textContent.trim().startsWith( arguments[0])).click()", text)
    def field(self, label, value):
        self.wait(f"!document.querySelector('.tabs button:disabled') && Array.from(document.querySelectorAll('label')).some(l => l.textContent.trim().startsWith({json.dumps(label)}) && (l.control || l.querySelector('input,textarea,select')))")
        self.js("const l=Array.from(document.querySelectorAll('label')).find(l=>l.textContent.trim()===arguments[0] || l.textContent.trim().startsWith(arguments[0])); const e=l.control || l.querySelector('input,textarea,select'); e.value=arguments[1]; e.dispatchEvent(new Event('input',{bubbles:true})); e.dispatchEvent(new Event('change',{bubbles:true}));", label, value)
    def has(self, text): self.wait(f'document.body.innerText.includes({json.dumps(text)})')
    def screenshot(self, name): (shots / (name + '.png')).write_bytes(base64.b64decode(self.call('GET', '/screenshot')))
    def ipc(self, request):
        return self.call('POST', '/execute/async', {'script': "const done=arguments[arguments.length-1]; window.__TAURI_INTERNALS__.invoke('service',{request:arguments[0]}).then(data=>done({ok:true,data})).catch(error=>done({ok:false,error}));", 'args':[request]})
    def close(self): self.call('DELETE', '')

# First and repeated lookups must fit the desktop deadline after service readiness.
for attempt in range(2):
    started = time.monotonic()
    result = subprocess.check_output(['su','-s','/bin/sh','alice','-c',shlex.join(['busctl','--timeout=8','--system','call','org.commons.Collaboration','/org/commons/Collaboration','org.commons.Collaboration1','FindTimezones','s','New_York'])], text=True)
    assert '"America/New_York"' in result, result
    print('Timezone lookup after readiness (including process startup)', attempt, round(time.monotonic() - started, 3), flush=True)
alice = Desktop(4445)
bob = Desktop(4446)
alice.screenshot('initial-native')
alice.click('# Workshop')
alice.has('No messages yet')
alice.field('Message', 'Hello from Alice in the native desktop')
alice.click('Send message')
alice.has('Message saved.')
bob.click('# Workshop')
bob.has('Hello from Alice in the native desktop')
bob.field('Message', 'Bob replies from his own Linux session')
bob.click('Send message')
alice.has('Bob replies from his own Linux session')
alice.screenshot('chat-wide')
bob.screenshot('bob-native')
print('Native Tauri/D-Bus two-user smoke passed', flush=True)

def cli(user, *args):
    output = subprocess.check_output(['su', '-s', '/bin/sh', user, '-c', shlex.join(['commonsctl', *args])], text=True)
    return json.loads(output) if output.strip() else None

def send(user, text, bot=False):
    return cli(user, 'send', seed['channel']['id'], text, '--request-key', str(uuid.uuid4()), *(['--bot'] if bot else []))

# Host operations never accept shell execution, supplied identities or bot provenance.
for request in ({'op':'shell','command':'touch /tmp/desktop-pwned'}, {'op':'settings','uid':0}, {'op':'bind_user','account':'root'}, {'op':'save_profile','revision':1,'name':'x','avatar':'circle','principal_id':seed['bob']['principal_id']}):
    assert not alice.ipc(request)['ok'], request
assert not Path('/tmp/desktop-pwned').exists()
assert alice.ipc({'op':'settings'})['data']['profile']['principal_id'] == seed['alice']['principal_id']
assert bob.ipc({'op':'settings'})['data']['profile']['principal_id'] == seed['bob']['principal_id']
assert not alice.ipc({'op':'profile','id':'not-an-id'})['ok']
assert alice.js('return nativeRequestFailures.length > 0'), 'Native failure diagnostics did not capture the rejected request'
alice.js('nativeRequestFailures = []')

# Real settings UI, including a stale form changed by another local client.
alice.click('Settings')
alice.field('Display name', 'System')
alice.field('Avatar', 'diamond')
alice.click('Save profile')
alice.has('Profile saved.')
alice.field('Search timezones', 'New York')
alice.click('Find timezones')
alice.field('Matching timezones', 'America/New_York')
alice.field('Appearance', 'dark')
alice.field('Notifications', 'mentions')
alice.click('Save preferences')
alice.has('Preferences saved.')
alice.wait("document.querySelector('.app').dataset.theme === 'dark' && document.querySelector('.community-shell').dataset.theme === 'dark'")
alice.screenshot('settings-dark')
import runpy
usability = runpy.run_path('/etc/usability-native.py')
usability['run'](alice)
address = Path('/run/commons-test-alice/bus-address').read_text()
subprocess.check_call(['su','-s','/bin/sh','alice','-c',shlex.join(['env','DBUS_SESSION_BUS_ADDRESS=' + address, 'DISPLAY=:11', 'commons-accessibility-test'])])
current = cli('alice', 'settings')
cli('alice', 'set-profile', str(current['revision']), 'Alice', 'triangle')
alice.field('Display name', 'Stale overwrite')
alice.click('Save profile')
alice.has('Settings changed in another client')
alice.wait("document.activeElement === document.querySelector('.settings-panel form [role=status]')")
usability['focus_ring_visible'](alice)
alice.screenshot('settings-conflict-recovery')
alice.call('POST', '/window/rect', {'width':800, 'height':600})
alice.js("document.documentElement.style.fontSize='200%'")
alice.click('Save profile')
alice.wait("document.activeElement === document.querySelector('.settings-panel form [role=status]')")
usability['focus_ring_visible'](alice)
alice.screenshot('settings-conflict-200-percent')
alice.js("document.documentElement.style.fontSize=''")
alice.call('POST', '/window/rect', {'width':1100, 'height':760})
assert cli('alice', 'settings')['profile']['display_name'] == 'Alice'
alice.click('Reload saved settings')
alice.has('Unsaved edits will be discarded')
alice.click('Keep editing settings')
assert alice.js("return document.querySelector('input').value") == 'Stale overwrite'
alice.click('Reload saved settings')
alice.click('Confirm reload settings')
alice.wait("document.querySelector('input').value === 'Alice'")

# An uncertain send retries its original key after the host deadline expires.
alice.click('Chat')
alice.click('# Workshop')
delay_sql = """CREATE FUNCTION desktop_test_delay() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_sleep(11); RETURN NEW; END; $$;
CREATE TRIGGER desktop_test_delay BEFORE INSERT ON messages FOR EACH ROW WHEN (NEW.payload->>'text'='One message despite an uncertain send') EXECUTE FUNCTION desktop_test_delay();"""
subprocess.check_call(['su','-s','/bin/sh','commons-collaboration','-c',shlex.join(['psql','-d','commons-collaboration','-v','ON_ERROR_STOP=1','-c',delay_sql])])
alice.field('Message', 'One message despite an uncertain send')
alice.click('Send message')
alice.has('Disconnected. Private views were cleared')
# Dropping the trigger waits for the in-flight write's table lock to release.
subprocess.check_call(['su','-s','/bin/sh','commons-collaboration','-c',shlex.join(['psql','-d','commons-collaboration','-v','ON_ERROR_STOP=1','-c','DROP TRIGGER desktop_test_delay ON messages; DROP FUNCTION desktop_test_delay();'])])
alice.click('Reconnect')
alice.has('Connected')
cli('alice','create-channel','Retry isolation')
alice.click('Refresh lists'); alice.click('# Retry isolation')
alice.field('Message','A newer draft while the attempt is pending')
alice.click('Retry pending action')
alice.has('Pending action confirmed')
assert alice.js("return document.querySelector('.composer textarea').value") == 'A newer draft while the attempt is pending'
alice.click('# Workshop')
alice.has('One message despite an uncertain send')
count_sql = "SELECT count(*) FROM messages WHERE payload->>'text'='One message despite an uncertain send'"
count = subprocess.check_output(['su','-s','/bin/sh','commons-collaboration','-c',shlex.join(['psql','-d','commons-collaboration','-At','-c',count_sql])], text=True).strip()
assert count == '1', count
if bob.js("return document.querySelector('.connection').textContent === 'Disconnected'"):
    bob.click('Reconnect')
    bob.has('Connected')

# Hostile source text remains text, not executable DOM or navigable links.
alice.click('Chat')
alice.click('# Workshop')
alice.field('Message', '<img src=x onerror="window.pwned=true"> [link](javascript:alert(1))')
alice.click('Send message')
alice.has('Message saved.')
assert not alice.js('return !!window.pwned')
assert alice.js("return document.querySelectorAll('.timeline img,.timeline script,.timeline a,.timeline iframe').length") == 0
send('helper', 'Build complete. The workshop is ready.', bot=True)
alice.has('Build complete. The workshop is ready.')
assert alice.js("return Array.from(document.querySelectorAll('article')).some(a=>a.innerText.includes('Build complete') && a.innerText.includes('Bot'))")
unknown = send('alice', 'placeholder for future extension')
statement = "UPDATE messages SET kind='future',payload='{\"html\":\"private opaque payload\"}' WHERE id='" + unknown['base']['id'] + "'"
subprocess.check_call(['su','-s','/bin/sh','commons-collaboration','-c',shlex.join(['psql','-d','commons-collaboration','-v','ON_ERROR_STOP=1','-c',statement])])
alice.click('# Workshop')
alice.has('Unsupported message')
assert 'private opaque payload' not in alice.js('return document.body.innerText')

# Saved notification level and mute affect the actual sidebar attention badge.
assert alice.js("return document.querySelector('aside .count') === null")
cli('helper','chat-send',seed['channel']['id'],'A note for Alice','--request-key',str(uuid.uuid4()),'--bot','--mention',seed['alice']['principal_id'])
alice.wait("document.querySelector('aside .count')?.textContent === '1'")
alice.click('Mute')
alice.wait("document.querySelector('aside .count') === null")
send('bob', 'Muted conversations still deliver messages')
alice.has('Muted conversations still deliver messages')
alice.click('Unmute')
alice.wait("document.querySelector('aside .count')?.textContent === '1'")
alice.click('Mark shown messages read')
alice.wait("document.querySelector('aside .count') === null")

# Forum creation and replies use the same packaged client and real identities.
alice.click('Forum')
alice.click('Ideas and decisions')
alice.click('New topic')
alice.field('Topic title', 'A shared workshop for the team')
alice.field('Opening message', 'What should we make room for next?')
alice.click('Create topic')
alice.has('What should we make room for next?')
bob.click('Forum')
bob.click('Ideas and decisions')
bob.click('A shared workshop for the team')
bob.field('Message', 'A quiet space for long-form ideas.')
bob.click('Send message')
alice.has('A quiet space for long-form ideas.')
alice.click('Close topic')
bob.has('This topic is closed to new replies.')
assert bob.js("return Array.from(document.querySelectorAll('.composer button')).find(b=>b.textContent==='Send message').disabled")
alice.has('Topic closed')
alice.screenshot('forum-dark')

# Resize the actual native window, verify layout and keyboard focus, then capture it.
alice.call('POST', '/window/rect', {'width':520,'height':760})
alice.wait('window.innerWidth < 700')
time.sleep(.4)
assert alice.js('return document.documentElement.scrollWidth <= window.innerWidth + 1'), alice.js("return {width:innerWidth,scroll:document.documentElement.scrollWidth,overflow:Array.from(document.querySelectorAll('*')).filter(e=>e.getBoundingClientRect().right>innerWidth+1).map(e=>({tag:e.tagName,cls:e.className,width:e.getBoundingClientRect().width,right:e.getBoundingClientRect().right,text:e.textContent.slice(0,60)}))}")
alice.js("document.querySelector('.tabs button').focus()")
alice.call('POST','/actions',{'actions':[{'type':'key','id':'keyboard','actions':[{'type':'keyDown','value':'\ue004'},{'type':'keyUp','value':'\ue004'}]}]})
assert alice.js("return document.activeElement.tagName === 'BUTTON'")
alice.screenshot('forum-narrow')
alice.call('POST', '/window/rect', {'width':1100,'height':760})

# Live access loss must clear bodies, lists, profiles, drafts and notices.
bob.click('Chat')
bob.click('# Workshop')
bob.has('Hello from Alice')
cli('alice','set-member',seed['channel']['id'],seed['bob']['principal_id'],'none')
bob.has('Private views were cleared')
assert 'Hello from Alice' not in bob.js('return document.body.innerText')
assert 'Workshop' not in bob.js('return document.body.innerText')
bob.screenshot('access-revoked')
bob.click('Reload available conversations')
bob.has('Connected')
bob.has('No channels are available to you yet')
assert 'Workshop' not in bob.js('return document.body.innerText')
cli('alice','set-member',seed['channel']['id'],seed['bob']['principal_id'],'member')
bob.click('Refresh lists')
bob.click('# Workshop')
bob.has('Hello from Alice')

# Optional activity can be disabled without taking content workflows offline.
unit = subprocess.check_output(['systemctl','cat','commons-collaboration.service'], text=True)
start = [line.split('=',1)[1] for line in unit.splitlines() if line.startswith('ExecStart=') and line != 'ExecStart='][-1]
activity_override = Path('/run/systemd/system/commons-collaboration.service.d/desktop-no-activity.conf')
activity_override.parent.mkdir(parents=True, exist_ok=True)
activity_override.write_text('[Service]\nExecStart=\nExecStart=' + start + ' --disable-activity\n')
subprocess.check_call(['systemctl','daemon-reload'])
subprocess.check_call(['systemctl','restart','commons-collaboration.service'])
time.sleep(.3)
for client in (alice, bob):
    if client.js("return document.querySelector('.connection').textContent === 'Disconnected'"):
        client.click('Reconnect')
        client.has('Connected')
bob.click('Chat')
bob.click('# Workshop')
bob.has('Live activity unavailable')
assert bob.js("return document.querySelector('.connection').textContent === 'Connected'")
bob.field('Message','Chat still works without live activity')
bob.click('Send message')
bob.has('Message saved.')

# A disconnected service clears cached content; reconnect reloads persisted state.
outage = Path('/run/systemd/system/commons-collaboration.service.d/desktop-outage.conf')
outage.parent.mkdir(parents=True, exist_ok=True)
outage.write_text('[Unit]\nConditionPathExists=/run/commons-test-online\n')
subprocess.check_call(['systemctl','daemon-reload'])
# A concurrent desktop D-Bus activation must not replace the deliberate stop job.
subprocess.check_call(['systemctl','--job-mode=replace-irreversibly','stop','commons-collaboration.service'])
alice.has('Disconnected. Private views were cleared')
bob.has('Disconnected. Private views were cleared')
alice.screenshot('disconnected')
assert 'A quiet space' not in alice.js('return document.body.innerText')
outage.unlink()
subprocess.check_call(['systemctl','daemon-reload'])
subprocess.check_call(['systemctl','reset-failed'])
subprocess.check_call(['systemctl','start','commons-collaboration.service'])
alice.click('Reconnect')
alice.has('Connected')
alice.wait("document.querySelector('.app').dataset.theme === 'dark' && document.querySelector('.community-shell').dataset.theme === 'dark'")
alice.click('Chat')
alice.click('# Workshop')
alice.has('Hello from Alice')
alice.screenshot('chat-reconnected')
import importlib.util
navigation_spec = importlib.util.spec_from_file_location('navigation_native', '/etc/navigation-native.py')
navigation = importlib.util.module_from_spec(navigation_spec)
navigation_spec.loader.exec_module(navigation)
navigation.run(alice, bob, cli, seed)
composing_spec = importlib.util.spec_from_file_location('composing_native', '/etc/composing-native.py')
composing = importlib.util.module_from_spec(composing_spec)
composing_spec.loader.exec_module(composing)
composing.run(alice, bob, cli, seed)
alice.close()
bob.close()
# Launch through the installed desktop entry independently of WebDriver.
subprocess.check_call(['systemd-run','--unit=commons-entry-smoke','--uid=alice','--setenv=PATH=/run/current-system/sw/bin','--setenv=DISPLAY=:11','--setenv=XDG_RUNTIME_DIR=/run/commons-test-alice','dbus-run-session','--','sh','-c','gio launch /run/current-system/sw/share/applications/commons.desktop; sleep 300'])
for _ in range(100):
    result = subprocess.run(['xdotool','search','--name','^Commons$'], env={**os.environ,'DISPLAY':':11'}, capture_output=True, text=True)
    if result.returncode == 0: break
    time.sleep(.1)
else: raise AssertionError('desktop entry did not open a window')
time.sleep(2)
subprocess.check_call(['scrot','/tmp/commons-screenshots/desktop-entry.png'], env={**os.environ,'DISPLAY':':11'})
subprocess.check_call(['systemctl','stop','commons-entry-smoke'])
print('Native desktop workflows, security, recovery, layout and screenshots passed', flush=True)
