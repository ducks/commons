"""Small driver entrypoint; NixOS orchestrates each client and server independently."""
import json
import sys
from pathlib import Path
from native_desktop import Desktop

command = json.loads(sys.argv[1])
session_path = Path('/tmp/commons-webdriver-session')
if command['op'] == 'start':
    app = Desktop()
    session_path.write_text(app.session)
    print(json.dumps({'started': True}))
    sys.exit(0)
app = Desktop(session_path.read_text())
op = command['op']
if op == 'join':
    app.click('Add community')
    app.field('Community address', command['address'])
    app.click('Inspect community')
    app.has('You are joining')
    assert command['node_id'] in app.js('return document.body.textContent')
    app.field('Invitation secret', command['secret'])
    app.field('Device name', command['name'])
    app.click('Accept identity and join')
    app.click('Skip for now')
    app.click('# Network workshop')
    result = app.manage('list')
    assert result['ok'], result
    print(json.dumps(result['data'][0]))
elif op == 'click':
    app.click(command['text'])
elif op == 'field':
    app.field(command['label'], command['value'])
elif op == 'has':
    app.has(command['text'])
elif op == 'absent':
    app.wait(f'!document.body.innerText.includes({json.dumps(command["text"])})')
elif op == 'screenshot':
    app.screenshot(command['name'])
elif op == 'service':
    print(json.dumps(app.operation(command['id'], command['operation'], **command.get('fields', {}))))
elif op == 'manage':
    print(json.dumps(app.manage(command['operation'], **command.get('fields', {}))))
elif op == 'close':
    app.close()
else:
    raise AssertionError('unknown fixture command')
