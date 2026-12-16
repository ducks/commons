import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import Workspace from './Workspace.svelte';
import { page, request } from './api';
import type { Envelope } from './types';
vi.mock('./api', () => ({page:vi.fn(),request:vi.fn()}));
afterEach(() => { cleanup(); vi.clearAllMocks(); });
function fixture() {
  const state = { failure:'', denied:false, revokedSpace:false, principal:'p', hidden:false, closed:false, calls:[] as {op:string; fields:any}[] };
  const conversation = (id:string) => ({id,scope_id:id,title:id,kind:id==='topic'?'topic':'channel',role:'owner'});
  const message = ():Envelope => ({base:{id:'m',conversation_id:'one',author_id:'p',position:1,revision:1,hidden:state.hidden,reply_to:'',created_at_ms:1},kind:'user',payload_version:1,payload_json:state.hidden?'':JSON.stringify({text:'Original message'})});
  vi.mocked(page).mockImplementation(async op => { if (op === 'topics' && state.revokedSpace) throw {code:'AccessDenied'}; return {items:op==='chats'?['one','two'].map(id=>({channel:conversation(id)})):op==='spaces'?[{id:'s',title:'Ideas',kind:'space',role:'owner'}]:op==='topics'?[{conversation:conversation('topic'),closed:state.closed,revision:1}]:[],next_cursor:''}; });
  vi.mocked(request).mockImplementation(async (op, fields:any) => {
    state.calls.push({op,fields});
    if (state.denied) throw {code:'AccessDenied'};
    if (['send','edit','open_topic'].includes(op) && state.failure) throw {code:state.failure,message:'Rejected operation',retry_after_seconds:0};
    if (op==='settings') return {profile:{principal_id:state.principal,display_name:'Alice',kind:'human',avatar:'circle'},revision:1,timezone:'UTC',theme:'light',notification_level:'all'};
    if (op==='conversation') return conversation(fields.id);
    if (op==='topic') return {conversation:conversation('topic'),closed:state.closed,revision:1};
    if (op==='message_window') return {items:fields.id==='one'?[message()]:[],has_older:false,has_newer:false};
    if (op==='message') return message();
    if (op==='profile') return {principal_id:'p',display_name:'Alice',kind:'human'};
    if (op==='conversation_preferences') return {revision:1,muted:false};
    if (op==='notifications') return {attention_count:0};
    if (op==='changes') return {items:[],cursor:'cursor'};
    if (op==='begin') return 'cursor';
    return null;
  });
  const view = render(Workspace);
  async function click(name:string) { const button=await view.findByRole('button',{name}); await waitFor(()=>expect((button as HTMLButtonElement).disabled).toBe(false)); await fireEvent.click(button); await waitFor(() => { const reconnect=view.container.querySelector('.welcome button'); if (reconnect) expect((reconnect as HTMLButtonElement).disabled).toBe(false); else expect(view.container.querySelector('.tabs button:disabled')).toBeNull(); }); }
  async function input(value:string,label='Message') { const element=await view.findByLabelText(label) as HTMLTextAreaElement; await waitFor(()=>expect(element.disabled).toBe(false)); await fireEvent.input(element,{target:{value}}); return element; }
  return {state,view,click,input};
}
it('restores new and edit drafts separately, reauthorizes and discards explicitly', async () => {
  const {view,click,input,state}=fixture();
  await click('# one'); await input('Unsent new message'); await click('Edit'); await input('Unsent edit','Edit message');
  await click('# two'); await input('Other conversation'); await click('Settings'); await click('Chat');
  expect((view.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('Other conversation');
  await click('# one'); expect((view.getByLabelText('Edit message') as HTMLTextAreaElement).value).toBe('Unsent edit');
  state.failure='Conflict'; await click('Save edit'); await view.findByText(/Edit rejected:/);
  expect((view.getByLabelText('Edit message') as HTMLTextAreaElement).value).toBe('Unsent edit');
  await click('Discard edit'); await click('Keep draft'); expect(view.getByLabelText('Edit message')).toBeDefined();
  await click('Discard edit'); await click('Confirm discard');
  expect((view.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('Unsent new message');
  await click('Settings'); state.denied=true; await click('Chat'); await view.findByRole('heading', {name:'Your access changed'});
  state.denied=false; await click('Reload available conversations'); await click('# one'); expect((view.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('');
});
it('retries the exact unknown attempt without sending or clearing a newer draft', async () => {
  const {state,view,click,input}=fixture();
  await click('# one'); await input('Original attempt'); state.failure='Unavailable'; await click('Send message');
  await view.findByText(/Disconnected. Private views/);
  const original=state.calls.find(c=>c.op==='send')!.fields;
  state.failure=''; await click('Reconnect');
  await click('Forum'); await click('Ideas'); await click('New topic'); await input('Held topic','Topic title'); const opening=await input('Held opening','Opening message');
  expect((view.getByRole('button',{name:'Create topic'}) as HTMLButtonElement).disabled).toBe(true);
  await fireEvent.keyDown(opening,{key:'Enter',ctrlKey:true}); expect(state.calls.filter(c=>c.op==='open_topic')).toHaveLength(0);
  await click('Chat'); await click('# two'); await input('Keep this new draft');
  expect((view.getByRole('button',{name:'Send message'}) as HTMLButtonElement).disabled).toBe(true);
  await click('Retry pending action'); await view.findByText(/Pending action confirmed/);
  expect(state.calls.filter(c=>c.op==='send').map(c=>c.fields)).toEqual([original,original]);
  expect((view.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('Keep this new draft');
});
it('bounds and refreshes authorized reply previews and guards keyboard/IME submission', async () => {
  const {state,view,click,input}=fixture();
  await click('# one'); await click('Reply'); await view.findByText(/Replying to Alice: Original message/);
  await click('Settings'); state.hidden=true; await click('Chat'); await view.findByText(/Referenced message unavailable/);
  const composer=await input('Reply text');
  await fireEvent.keyDown(composer,{key:'Enter'});
  await fireEvent.compositionStart(composer); await fireEvent.keyDown(composer,{key:'Enter',ctrlKey:true});
  await fireEvent.compositionEnd(composer); await fireEvent.keyDown(composer,{key:'Enter',ctrlKey:true,isComposing:true});
  expect(state.calls.filter(c=>c.op==='send')).toHaveLength(0);
  await fireEvent.keyDown(composer,{key:'Enter',ctrlKey:true});
  await waitFor(()=>expect(state.calls.filter(c=>c.op==='send')).toHaveLength(1));
  expect(state.calls.find(c=>c.op==='send')!.fields).toMatchObject({reply:'m',text:'Reply text'});
});
it('keeps topic drafts per space and shows closed-topic drafts without allowing a send', async () => {
  const {view,state,click,input}=fixture();
  await click('Forum'); await click('Ideas'); await click('New topic'); await input('New title','Topic title'); await input('Opening text','Opening message');
  await click('Chat'); await click('Forum');
  expect((view.getByLabelText('Opening message') as HTMLTextAreaElement).value).toBe('Opening text');
  await click('topic Open'); await input('Reply before closure'); state.closed=true; await click('Settings'); await click('Forum');
  expect((view.getByLabelText('Message') as HTMLTextAreaElement).value).toBe('Reply before closure');
  expect((view.getByRole('button',{name:'Send message'}) as HTMLButtonElement).disabled).toBe(true);
});
it('requires confirmation before hiding and reloading over an edit', async () => {
  const {state,view,click,input}=fixture();
  await click('# one'); await click('Hide'); expect(state.calls.filter(c=>c.op==='hide')).toHaveLength(0);
  await waitFor(()=>expect(document.activeElement?.id).toBe('confirmation-local'));
  await click('Keep message'); await click('Edit'); await input('My changes','Edit message');
  await click('Reload saved message'); await click('Keep editing'); expect((view.getByLabelText('Edit message') as HTMLTextAreaElement).value).toBe('My changes');
  await click('Reload saved message'); await click('Confirm reload'); expect((view.getByLabelText('Edit message') as HTMLTextAreaElement).value).toBe('Original message');
  await click('Hide'); await click('Confirm hide'); await waitFor(()=>expect(state.calls.filter(c=>c.op==='hide')).toHaveLength(1));
});
it('retains original keys after a rejected retry and clears them on account change', async () => {
  const {state,view,click,input}=fixture();
  await click('# one'); await input('Unknown write'); state.failure='Unavailable'; await click('Send message'); await view.findByText(/Disconnected. Private views/);
  state.failure='RateLimited'; await click('Reconnect'); await click('Retry pending action');
  await view.findByText(/original outcome remains unconfirmed/);
  const sends=state.calls.filter(c=>c.op==='send'); expect(sends[0].fields).toEqual(sends[1].fields);
  state.failure=''; state.principal='different';
  // Polling or explicit activation detects a changed authenticated account.
  await view.component.activate();
  await view.findByRole('heading', {name:'Your account needs attention'});
  expect(view.queryByRole('button',{name:'Retry pending action'})).toBeNull();
});
it('blocks navigation at the byte limit until the user explicitly discards work', async () => {
  const {view,click,input}=fixture();
  const text='漢'.repeat(16000);
  await click('# one'); await input(text); await click('Edit'); await input(text,'Edit message');
  await click('# two'); await view.findByText(/Draft storage is full/);
  expect((view.getByLabelText('Edit message') as HTMLTextAreaElement).value).toBe(text);
  expect(view.getByRole('heading',{name:'one'})).toBeDefined();
  await click('Discard edit'); await click('Confirm discard'); await click('# two'); await click('# one');
  expect((view.getByLabelText('Message') as HTMLTextAreaElement).value).toBe(text);
});

it('reauthorizes a forum space before restoring an unsent topic draft', async () => {
  const {view,state,click,input}=fixture();
  await click('Forum'); await click('Ideas'); await click('New topic'); await input('Private opening','Opening message');
  await click('Settings'); state.revokedSpace=true; await click('Forum');
  await view.findByRole('heading', {name:'Your access changed'});
  expect(view.queryByLabelText('Opening message')).toBeNull();
  state.revokedSpace=false; await click('Reload available conversations'); await click('Forum'); await click('Ideas'); await click('New topic');
  expect((view.getByLabelText('Opening message') as HTMLTextAreaElement).value).toBe('');
});
