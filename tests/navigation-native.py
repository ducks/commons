"""Real-service history bounds and native location/list navigation."""
import json
import re
import shlex
import subprocess
import time
from pathlib import Path


def run(alice, bob, cli, seed):
    def sql(statement, result=False):
        command = ['su', '-s', '/bin/sh', 'commons-collaboration', '-c', shlex.join(['psql', '-d', 'commons-collaboration', '-v', 'ON_ERROR_STOP=1', '-At', '-c', statement])]
        return subprocess.check_output(command, text=True).strip() if result else subprocess.check_call(command, stdout=subprocess.DEVNULL)

    channel = cli('alice', 'create-channel', 'Long history')
    cid, author = channel['id'], seed['alice']['principal_id']
    total = 100008
    sql(f"INSERT INTO messages(id,conversation_id,author_id,position,kind,payload_version,payload) SELECT md5('history-fixture-'||g)::uuid::text,'{cid}','{author}',g,'user',1,jsonb_build_object('text','History '||g) FROM generate_series(1,{total}) AS g; UPDATE conversations SET next_position={total+1} WHERE id='{cid}'; ANALYZE messages;")
    def window(app, direction='latest', anchor=0):
        return app.ipc({'op':'message_window','id':cid,'direction':direction,'anchor':anchor})
    latest = window(alice)['data']
    assert [m['base']['position'] for m in latest['items']] == list(range(total-19,total+1))
    assert latest['has_older'] and not latest['has_newer']
    earlier = window(alice, 'before', total-19)['data']
    assert [m['base']['position'] for m in earlier['items']] == list(range(total-39,total-19))
    assert earlier['has_older'] and earlier['has_newer']
    assert window(alice, 'after', total-20)['data'] == latest
    assert window(alice, 'after', 0)['data']['items'][0]['base']['position'] == 1
    assert not window(alice, 'before', 1)['data']['items']
    for direction, anchor in [('latest',1), ('unbounded',0), ('after',9223372036854775808)]:
        assert not window(alice, direction, anchor)['ok']
    assert window(bob)['error']['code'] == 'AccessDenied'
    plan = json.loads(sql(f"EXPLAIN (ANALYZE, FORMAT JSON) SELECT * FROM messages WHERE conversation_id='{cid}' AND position>0 ORDER BY position DESC LIMIT 20", result=True))[0]['Plan']
    assert plan['Actual Rows'] == 20
    assert plan['Plans'][0]['Node Type'] == 'Index Scan' and plan['Plans'][0]['Scan Direction'] == 'Backward', plan
    assert cli('alice', 'read-position', cid)['position'] == 0

    alice.click('Chat')
    alice.click('Refresh lists')
    # Observe native IPC transport without replacing any service responses.
    # Tauri's invoke property is read-only; Linux sends its calls through fetch.
    alice.js("""window.navigationCalls=[]; window.navigationCapture=false; window.navigationTarget=arguments[0];
const originalFetch=window.fetch;
const serviceUrl=window.__TAURI_INTERNALS__.convertFileSrc('service','ipc');
window.fetch=function(url,options) {
  if(url===serviceUrl) {
    const request=JSON.parse(options.body).request;
    if(request.op==='conversation' && request.id===window.navigationTarget) window.navigationCapture=true;
    if(window.navigationCapture) window.navigationCalls.push(request.op);
    if(request.op==='conversation_preferences' && request.id===window.navigationTarget) window.navigationCapture=false;
  }
  return originalFetch.call(this,url,options);
};""", cid)
    alice.click('# Long history')
    alice.has('History 100008')
    calls = alice.js('return window.navigationCalls')
    # Background work can precede the click; the conversation lookup starts the action.
    calls = calls[calls.index('conversation'):]
    assert calls.count('message_window') == 1 and 'messages' not in calls, calls
    assert len(calls) <= 23, calls
    assert cli('alice', 'read-position', cid)['position'] == 0
    alice.click('Older messages')
    alice.has('History 99988')
    assert 'History 100008' not in alice.js('return document.body.innerText')
    alice.click('Settings')
    alice.click('Chat')
    alice.has('History 99988')
    assert 'History 100008' not in alice.js('return document.body.innerText')
    alice.click('Mark shown messages read')
    alice.has('Read through the displayed messages')
    assert cli('alice', 'read-position', cid)['position'] == 99988
    alice.click('Latest')
    alice.has('History 100008')
    assert cli('alice', 'read-position', cid)['position'] == 99988
    alice.screenshot('navigation-latest-large-history')

    # Hidden and unsupported payloads are sanitized in positional windows too.
    sql(f"UPDATE messages SET hidden=true,payload=NULL WHERE conversation_id='{cid}' AND position={total}; UPDATE messages SET kind='future',payload='{{\"private\":\"not for rendering\"}}' WHERE conversation_id='{cid}' AND position={total-1}")
    rows = window(alice)['data']['items']
    assert rows[-1]['base']['hidden'] and rows[-1]['payload_json'] == ''
    assert rows[-2]['kind'] == 'future' and rows[-2]['payload_json'] == ''

    # Server configuration, not the desktop's preferred window, sets the hard cap.
    unit = subprocess.check_output(['systemctl','cat','commons-collaboration.service'],text=True)
    start = [line.split('=',1)[1] for line in unit.splitlines() if line.startswith('ExecStart=') and line != 'ExecStart='][-1]
    override = Path('/run/systemd/system/commons-collaboration.service.d/zz-navigation-limit.conf')
    override.write_text('[Service]\nExecStart=\nExecStart=' + re.sub(r'--max-page-size \d+', '--max-page-size 1', start) + '\n')
    subprocess.check_call(['systemctl','daemon-reload'])
    subprocess.check_call(['systemctl','restart','commons-collaboration.service'])
    capped = window(alice)
    assert capped['ok'], capped
    assert len(capped['data']['items']) == 1 and capped['data']['items'][0]['base']['position'] == total
    # More than one desktop list page, then recover the previous list position.
    for index in range(22):
        cli('alice', 'create-channel', 'Extra channel ' + str(index))
    if alice.js("return document.querySelector('.connection').textContent === 'Disconnected'"):
        alice.click('Reconnect'); alice.has('Connected'); alice.click('Chat')
    alice.click('Refresh lists')
    alice.wait("!document.querySelector('button.refresh').disabled")
    first = alice.js("return Array.from(document.querySelectorAll('aside .list-item')).map(b=>b.textContent)")
    alice.click('Next channels')
    alice.wait("document.querySelector('button.refresh') && Array.from(document.querySelectorAll('button')).some(b=>b.textContent==='Previous channels' && !b.disabled)")
    assert alice.js("return Array.from(document.querySelectorAll('aside .list-item')).map(b=>b.textContent)") != first
    alice.click('Previous channels')
    alice.wait('JSON.stringify(Array.from(document.querySelectorAll("aside .list-item")).map(b=>b.textContent)) === ' + json.dumps(json.dumps(first, separators=(',',':'))))

    override.unlink()
    subprocess.check_call(['systemctl','daemon-reload'])
    subprocess.check_call(['systemctl','restart','commons-collaboration.service'])
    time.sleep(.3)
    if alice.js("return document.querySelector('.connection').textContent === 'Disconnected'"):
        alice.click('Reconnect'); alice.has('Connected'); alice.click('Chat')
    print(f'Native navigation: {total} real messages, {len(calls)} calls to open latest, indexed tail lookup, read boundary, tab restore and configured cap passed', flush=True)
