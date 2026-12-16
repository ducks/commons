"""Composer state through the native desktop and real collaboration service."""
import json
import time
import uuid


def run(alice, bob, cli, seed):
    def current(label='Message'):
        alice.wait(f"Array.from(document.querySelectorAll('label')).some(e => e.textContent === {json.dumps(label)} && e.control)")
        return alice.js("return Array.from(document.querySelectorAll('label')).find(e=>e.textContent===arguments[0]).control.value", label)

    def message_action(mid, label):
        alice.wait("!document.querySelector('.tabs button:disabled')")
        alice.js("Array.from(document.querySelector('[data-message=\"'+arguments[0]+'\"]').querySelectorAll('button')).find(b=>b.textContent===arguments[1]).click()", mid, label)

    def channel(name):
        alice.click('Refresh lists')
        for _ in range(4):
            alice.wait("!document.querySelector('button.refresh').disabled")
            if alice.js("return Array.from(document.querySelectorAll('aside button')).some(b=>b.textContent.trim().startsWith(arguments[0]))", '# ' + name):
                alice.click('# ' + name)
                return
            alice.click('Next channels')
        raise AssertionError('Channel not found: ' + name)

    def capture(name):
        alice.js("document.querySelector('.composer').scrollIntoView({block:'center'})")
        alice.screenshot(name)

    def keys(values):
        alice.call('POST', '/actions', {'actions':[{'type':'key','id':'keyboard','actions':[{'type':kind,'value':value} for kind,value in values]}]})

    first = cli('alice','create-channel','Compose workshop')
    second = cli('alice','create-channel','Draft destination')
    original = cli('alice','send',first['id'],'Reference from Alice','--request-key',str(uuid.uuid4()))
    mid = original['base']['id']
    alice.click('Chat'); alice.click('Refresh lists'); channel('Compose workshop')
    alice.has('Reference from Alice')
    alice.field('Message','Separate new-message draft')
    message_action(mid,'Edit'); alice.field('Edit message','Unsent revised text')
    cli('alice','edit',mid,'1','Updated by another client')
    alice.click('Save edit'); alice.has('Edit rejected:')
    capture('composer-edit-conflict')
    channel('Draft destination'); alice.field('Message','Other channel draft')
    alice.click('Settings'); alice.click('Chat')
    alice.wait("document.querySelector('.composer textarea')?.value === 'Other channel draft'")
    channel('Compose workshop')
    alice.wait("document.querySelector('.composer textarea')?.value === 'Unsent revised text'")
    alice.click('Reload saved message'); alice.click('Keep editing')
    assert current('Edit message') == 'Unsent revised text'
    alice.click('Reload saved message'); alice.click('Confirm reload')
    alice.wait("document.querySelector('.composer textarea')?.value === 'Updated by another client'")
    alice.click('Discard edit'); alice.click('Confirm discard')
    alice.wait("document.querySelector('.composer textarea')?.value === 'Separate new-message draft'")
    message_action(mid,'Reply'); alice.has('Replying to Alice: Updated by another client')
    capture('composer-reply-draft')
    alice.call('POST','/window/rect',{'width':520,'height':760})
    alice.wait('window.innerWidth < 700'); time.sleep(.4)
    assert alice.js('return document.documentElement.scrollWidth <= innerWidth + 1')
    capture('composer-reply-narrow')
    alice.call('POST','/window/rect',{'width':1100,'height':760})
    alice.field('Message','Keyboard reply')
    alice.js("document.querySelector('.composer textarea').focus()")
    keys([('keyDown','\ue007'),('keyUp','\ue007')])
    assert current().endswith('\n'), current()
    alice.js("const e=document.querySelector('.composer textarea'); e.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true})); e.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'Enter',ctrlKey:true})); e.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true})); e.dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'Enter',ctrlKey:true,isComposing:true}));")
    assert len(cli('alice','messages',first['id'])['items']) == 1
    keys([('keyDown','\ue009'),('keyDown','\ue007'),('keyUp','\ue007'),('keyUp','\ue009')])
    alice.has('Message saved.')
    messages = cli('alice','messages',first['id'])['items']
    assert len(messages) == 2 and messages[-1]['base']['reply_to'] == mid
    assert json.loads(messages[-1]['payload_json'])['text'] == 'Keyboard reply\n'
    message_action(mid,'Reply'); alice.has('Replying to Alice: Updated by another client')
    message_action(mid,'Hide'); alice.has('Commons has no undo for hiding')
    alice.wait("document.activeElement.id === 'confirmation-local'")
    assert not cli('alice','message',mid)['base']['hidden']
    alice.click('Confirm hide'); alice.has('Referenced message unavailable')
    assert cli('alice','message',mid)['base']['hidden']
    alice.click('Remove reply reference')
    alice.field('Message','Keep until explicit discard')
    alice.click('Discard draft'); alice.click('Keep draft')
    assert current() == 'Keep until explicit discard'
    alice.click('Discard draft'); alice.click('Confirm discard')
    alice.wait("document.querySelector('.composer textarea')?.value === ''")

    forum = cli('alice','create-space','Draft forum')
    cli('alice','create-space','Other forum')
    alice.click('Refresh lists'); alice.click('Forum'); alice.click('Draft forum'); alice.click('New topic')
    alice.field('Topic title','Topic draft title'); alice.field('Opening message','Opening draft text')
    alice.click('Chat'); alice.click('Forum'); alice.has('Topic title')
    assert current('Opening message') == 'Opening draft text'
    alice.click('Other forum')
    alice.wait("document.querySelector('.section-title h1')?.textContent === 'Other forum' && !document.querySelector('.tabs button:disabled')")
    alice.click('New topic')
    assert current('Opening message') == ''
    alice.click('Draft forum')
    alice.wait("document.querySelector('.new-topic textarea')?.value === 'Opening draft text'")
    alice.click('Create topic'); alice.has('Opening draft text')
    alice.field('Message','Reply held while topic closes')
    alice.click('Close topic'); alice.has('This topic is closed to new replies')
    assert current() == 'Reply held while topic closes'
    alice.wait("!document.querySelector('.tabs button:disabled') && Array.from(document.querySelectorAll('.composer button')).find(b=>b.textContent==='Send message')?.disabled === true")
    capture('composer-closed-topic')
    alice.click('Back to topics'); alice.click('Topic draft title')
    alice.wait("document.querySelector('.composer textarea')?.value === 'Reply held while topic closes'")

    # Losing membership destroys stored drafts as well as the active view.
    cli('alice','set-member',first['id'],seed['bob']['principal_id'],'member')
    if bob.js("return document.querySelector('.connection').textContent === 'Disconnected'"): bob.click('Reconnect')
    bob.has('Connected'); bob.click('Refresh lists'); bob.click('# Compose workshop')
    bob.field('Message','Private draft that must disappear'); bob.click('Settings')
    cli('alice','set-member',first['id'],seed['bob']['principal_id'],'none')
    bob.has('Access changed')
    cli('alice','set-member',first['id'],seed['bob']['principal_id'],'member')
    bob.click('Reload available conversations'); bob.click('Chat'); bob.click('# Compose workshop')
    bob.wait("document.querySelector('.composer textarea')?.value === ''")
    print('Native composing: separate drafts/edits, revision conflict, authorized reply, keyboard/IME, hidden reference, explicit discard, topic closure and access-loss clearing passed', flush=True)
