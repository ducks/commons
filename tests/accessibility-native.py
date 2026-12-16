"""Read the real AT-SPI tree, separately from DOM/ARIA assertions."""
import json
import time
from pathlib import Path
import gi

gi.require_version('Atspi', '2.0')
from gi.repository import Atspi


def snapshot():
    desktop = Atspi.get_desktop(0)
    assert desktop is not None, 'No AT-SPI desktop registered'
    pending, nodes = [desktop], []
    while pending:
        accessible = pending.pop()
        assert len(nodes) < 1500, 'Unexpectedly large accessibility tree'
        nodes.append({'name':accessible.get_name(), 'role':accessible.get_role_name()})
        pending.extend(accessible.get_child_at_index(i) for i in range(accessible.get_child_count()))
    return nodes


deadline = time.monotonic() + 20
while True:
    nodes = snapshot()
    names = {node['name'] for node in nodes}
    if {'Chat', 'Forum', 'Settings', 'Save profile', 'Save preferences'} <= names: break
    if time.monotonic() >= deadline: raise AssertionError(nodes)
    time.sleep(.25)
for name in ('Save profile', 'Save preferences'):
    assert any(node['name'] == name and 'button' in node['role'] for node in nodes), nodes
Path('/tmp/commons-atspi.json').write_text(json.dumps(nodes, indent=2))
print('Native AT-SPI application and settings controls exposed; human screen-reader trial remains pending')
