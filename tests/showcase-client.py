"""Drive the visible native window; fixture credentials stay inside the guest."""
import json
import sys
from pathlib import Path
from native_desktop import Desktop

command = json.loads(sys.argv[1])
state = Path('/tmp/showcase-webdriver-session')
if command['op'] == 'start':
    app = Desktop()
    app.call('POST', '/window/rect', {'x': 0, 'y': 40, 'width': 1100, 'height': 970})
    state.write_text(app.session)
else:
    app = Desktop(state.read_text())
op = command['op']
if op == 'join':
    invite = json.loads(Path('/tmp/showcase-invite.json').read_text())
    app.click('Add community')
    app.field('Community address', command.get('address', 'https://alice'))
    app.click('Inspect community')
    app.has('You are joining')
    assert invite['node_id'] in app.js('return document.body.textContent')
    app.field('Invitation secret', invite['secret'])
    app.field('Device name', command['name'] + ' desktop')
    app.click('Accept identity and join')
    app.click('Skip for now')
    app.click('# Workshop')
    connection = app.manage('list')['data'][0]['id']
    settings = app.operation(connection, 'settings')['data']
    result = app.operation(connection, 'save_profile', revision=settings['revision'], name=command['name'], avatar='diamond' if command['name'] == 'Alice' else 'circle')
    assert result['ok'], result
    Path('/tmp/showcase-invite.json').unlink()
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
elif op == 'start':
    pass
else:
    raise AssertionError('Unknown showcase step')
