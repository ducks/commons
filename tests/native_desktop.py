"""Minimal native WebKit driver shared by network acceptance fixtures."""
import base64
import json
import time
import urllib.request
import urllib.error
from pathlib import Path

class Desktop:
    def __init__(self, session=''):
        self.session = session
        if session: return
        result = self.call('POST', '/session', {'capabilities': {'alwaysMatch': {'webkitgtk:browserOptions': {'binary': '/run/current-system/sw/bin/commons-desktop'}}}})
        self.session = result['sessionId']
        self.wait("document.querySelector('[data-ready=true]') !== null")
    def call(self, method, path, data=None):
        prefix = '/session/' + self.session if self.session else ''
        req = urllib.request.Request('http://127.0.0.1:4445' + prefix + path, data=None if data is None else json.dumps(data).encode(), method=method, headers={'Content-Type':'application/json'})
        try:
            with urllib.request.urlopen(req, timeout=60) as response: return json.load(response).get('value')
        except urllib.error.HTTPError as error: raise AssertionError(error.read().decode()) from error
    def js(self, script, *args): return self.call('POST', '/execute/sync', {'script':script, 'args':list(args)})
    def wait(self, expression, timeout=45):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.js('return ' + expression): return
            time.sleep(.15)
        raise AssertionError(self.js('return document.body.innerText'))
    def has(self, text): self.wait(f'document.body.innerText.includes({json.dumps(text)})')
    def click(self, text):
        self.wait(f"Array.from(document.querySelectorAll('button')).some(b=>b.offsetParent!==null && b.textContent.trim().startsWith({json.dumps(text)}) && !b.disabled)")
        self.js("Array.from(document.querySelectorAll('button')).find(b=>b.offsetParent!==null && b.textContent.trim().startsWith(arguments[0]) && !b.disabled).click()", text)
    def field(self, label, value):
        self.wait(f"Array.from(document.querySelectorAll('label')).some(l=>l.offsetParent!==null && l.textContent.trim().startsWith({json.dumps(label)}) && !(l.control || l.querySelector('input,textarea,select')).disabled)")
        self.js("const l=Array.from(document.querySelectorAll('label')).find(l=>l.offsetParent!==null && l.textContent.trim().startsWith(arguments[0])); const e=l.control || l.querySelector('input,textarea,select'); e.value=arguments[1]; e.dispatchEvent(new Event('input',{bubbles:true})); e.dispatchEvent(new Event('change',{bubbles:true}));", label, value)
    def ipc(self, command, args):
        return self.call('POST', '/execute/async', {'script':"const done=arguments[arguments.length-1]; window.__TAURI_INTERNALS__.invoke(arguments[0],arguments[1]).then(data=>done({ok:true,data})).catch(error=>done({ok:false,error}));", 'args':[command,args]})
    def manage(self, op, **fields): return self.ipc('connections', {'command':{'op':op, **fields}})
    def operation(self, connection_id, op, **fields): return self.ipc('service', {'connection':connection_id, 'request':{'op':op, **fields}})
    def screenshot(self, name):
        shots = Path('/tmp/commons-screenshots'); shots.mkdir(exist_ok=True)
        (shots / (name + '.png')).write_bytes(base64.b64decode(self.call('GET', '/screenshot')))
    def close(self): self.call('DELETE', '')
