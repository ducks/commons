import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import App from './Workspace.svelte';
import { page, request } from './api';
vi.mock('./api', () => ({ page: vi.fn(), request: vi.fn() }));
afterEach(cleanup);
it('does not restore a conversation when switching views during a background authorization check', async () => {
  const conversation = { id: 'c', scope_id: 'c', title: 'Workshop', kind: 'channel', role: 'member' };
  let pause = false;
  let release: ((value: unknown) => void) | undefined;
  vi.mocked(page).mockImplementation(async op => ({ items: op === 'chats' ? [{ channel: conversation }] : [], next_cursor: '' }));
  vi.mocked(request).mockImplementation(async op => {
    if (op === 'message_window') return { items:[], has_older:false, has_newer:false };
    if (op === 'begin') return 'cursor';
    if (op === 'settings') return { profile: { principal_id:'p', kind:'human', display_name:'Alice', avatar:'circle' }, revision:1, timezone:'UTC', theme:'light', notification_level:'all' };
    if (op === 'notifications') return { attention_count:0 };
    if (op === 'conversation_preferences') return { revision:1, muted:false };
    if (op === 'changes') return { items:[], cursor:'cursor', has_more:false };
    if (op === 'conversation') {
      if (pause) return new Promise(resolve => { release = resolve; });
      return conversation;
    }
    return null;
  });
  const view = render(App);
  await fireEvent.click(await view.findByRole('button', { name:'# Workshop' }));
  await view.findByRole('heading', { name:'Workshop' });
  pause = true;
  await waitFor(() => expect(release).toBeDefined(), { timeout:3000 });
  await fireEvent.click(view.getByRole('button', { name:/^Forum$/ }));
  pause = false;
  release!(conversation);
  await view.findByRole('heading', { name:'Give ideas a place to grow.' });
  expect(view.queryByRole('heading', { name:'Workshop' })).toBeNull();
});
it('freezes the composer while a send is pending, then clears only the accepted draft', async () => {
  const conversation = { id:'c', scope_id:'c', title:'Workshop', kind:'channel', role:'member' };
  let finish: ((value: unknown) => void) | undefined;
  vi.mocked(page).mockImplementation(async op => ({ items: op === 'chats' ? [{ channel:conversation }] : [], next_cursor:'' }));
  vi.mocked(request).mockImplementation(async op => {
    if (op === 'message_window') return { items:[], has_older:false, has_newer:false };
    if (op === 'begin') return 'cursor';
    if (op === 'settings') return { profile:{ principal_id:'p', kind:'human', display_name:'Alice', avatar:'circle' }, revision:1, timezone:'UTC', theme:'light', notification_level:'all' };
    if (op === 'notifications') return { attention_count:0 };
    if (op === 'conversation_preferences') return { revision:1, muted:false };
    if (op === 'conversation') return conversation;
    if (op === 'send') return new Promise(resolve => { finish = resolve; });
    if (op === 'changes') return { items:[], cursor:'cursor', has_more:false };
    return null;
  });
  const view = render(App);
  await fireEvent.click(await view.findByRole('button', { name:'# Workshop' }));
  const composer = await view.findByLabelText('Message') as HTMLTextAreaElement;
  await waitFor(() => expect(composer.disabled).toBe(false));
  await fireEvent.input(composer, { target:{ value:'Keep this draft until accepted' } });
  await fireEvent.click(view.getByRole('button', { name:'Send message' }));
  await waitFor(() => expect(finish).toBeDefined());
  expect(composer.disabled).toBe(true);
  expect(composer.value).toBe('Keep this draft until accepted');
  finish!(null);
  await waitFor(() => expect(composer.disabled).toBe(false));
  expect(composer.value).toBe('');
});
it('keeps authorized content usable when optional live activity is disabled', async () => {
  const conversation = { id:'c', scope_id:'c', title:'Workshop', kind:'channel', role:'member' };
  vi.mocked(page).mockImplementation(async op => ({ items:op === 'chats' ? [{ channel:conversation }] : [], next_cursor:'' }));
  vi.mocked(request).mockImplementation(async op => {
    if (op === 'message_window') return { items:[], has_older:false, has_newer:false };
    if (op === 'begin') return 'cursor';
    if (op === 'settings') return { profile:{ principal_id:'p', kind:'human', display_name:'Alice', avatar:'circle' }, revision:1, timezone:'UTC', theme:'light', notification_level:'all' };
    if (op === 'notifications') return { attention_count:0 };
    if (op === 'conversation_preferences') return { revision:1, muted:false };
    if (op === 'conversation') return conversation;
    if (op === 'changes') return { items:[], cursor:'cursor', has_more:false };
    if (op === 'presence') throw { code:'Unavailable', message:'activity disabled' };
    return null;
  });
  const view = render(App);
  await fireEvent.click(await view.findByRole('button', { name:'# Workshop' }));
  await view.findByText('Live activity unavailable', {}, { timeout:3000 });
  expect(view.getByText('Connected')).toBeDefined();
  expect((view.getByLabelText('Message') as HTMLTextAreaElement).disabled).toBe(false);
});

async function clickReady(view: { getByRole: (role: 'button', options: { name: string }) => HTMLElement }, name: string) {
  await waitFor(() => expect((view.getByRole('button', {name}) as HTMLButtonElement).disabled).toBe(false));
  await fireEvent.click(view.getByRole('button', {name}));
}
it('restores an older window through tabs only after authorizing it again', async () => {
  const conversation = { id:'c', scope_id:'c', title:'History', kind:'channel', role:'member' };
  let denied = false;
  vi.mocked(page).mockImplementation(async op => ({ items:op === 'chats' ? [{channel:conversation}] : [], next_cursor:'' }));
  vi.mocked(request).mockImplementation(async (op, fields: any) => {
    if (op === 'settings') return { profile:{principal_id:'p',kind:'human',display_name:'Alice',avatar:'circle'},revision:1,timezone:'UTC',theme:'light',notification_level:'all' };
    if (op === 'conversation') { if (denied) throw {code:'AccessDenied'}; return conversation; }
    if (op === 'message_window') {
      const position = fields.direction === 'latest' ? 100008 : 99988;
      return {items:[{base:{id:String(position),conversation_id:'c',author_id:'p',position,revision:1,hidden:false,reply_to:'',created_at_ms:1},kind:'user',payload_version:1,payload_json:JSON.stringify({text:'Message ' + position})}],has_older:true,has_newer:position < 100008};
    }
    if (op === 'profile') return {principal_id:'p',kind:'human',display_name:'Alice',avatar:'circle'};
    if (op === 'conversation_preferences') return {revision:1,muted:false};
    if (op === 'notifications') return {attention_count:0};
    if (op === 'begin') return 'cursor';
    if (op === 'changes') return {items:[],cursor:'cursor'};
    return null;
  });
  const view = render(App);
  await clickReady(view, '# History');
  await view.findByText('Message 100008');
  await clickReady(view, 'Older messages');
  await view.findByText('Message 99988');
  await clickReady(view, 'Settings');
  await clickReady(view, 'Chat');
  await view.findByText('Message 99988');
  expect(vi.mocked(request).mock.calls.some(([op, f]: any) => op === 'message_window' && f.direction === 'after' && f.anchor === 99987)).toBe(true);
  await clickReady(view, 'Settings');
  denied = true;
  await clickReady(view, 'Chat');
  await view.findByRole('heading', {name:'Your access changed'});
  expect(view.queryByText('Message 99988')).toBeNull();
  expect(view.queryByText('Message 100008')).toBeNull();
});
it('returns from a topic to its current list page and offers previous topics', async () => {
  const space = {id:'s',title:'Forum space'};
  const topic = (id: string) => ({conversation:{id,scope_id:'s',kind:'topic',title:id,role:'member'},revision:1,closed:false,last_position:0});
  vi.mocked(page).mockImplementation(async (op, _fields, cursor) => {
    if (op === 'spaces') return {items:[space],next_cursor:''};
    if (op === 'topics') return {items:[topic(cursor ? 'Second topic' : 'First topic')],next_cursor:cursor ? '' : 'next'};
    return {items:[],next_cursor:''};
  });
  vi.mocked(request).mockImplementation(async (op, fields: any) => {
    if (op === 'settings') return {profile:{principal_id:'p',kind:'human',display_name:'Alice',avatar:'circle'},revision:1,timezone:'UTC',theme:'light',notification_level:'all'};
    if (op === 'conversation') return topic(fields.id).conversation;
    if (op === 'topic') return topic(fields.id);
    if (op === 'message_window') return {items:[],has_older:false,has_newer:false};
    if (op === 'conversation_preferences') return {revision:1,muted:false};
    if (op === 'begin') return 'cursor';
    if (op === 'changes') return {items:[],cursor:'cursor'};
    return null;
  });
  const view = render(App);
  await waitFor(() => expect((view.getByRole('button', {name:'Forum'}) as HTMLButtonElement).disabled).toBe(false));
  await clickReady(view, 'Forum');
  await clickReady(view, 'Forum space');
  await clickReady(view, 'Next topics');
  await clickReady(view, 'Second topic Open');
  await clickReady(view, 'Back to topics');
  await view.findByRole('button', {name:'Second topic Open'});
  await waitFor(() => expect(document.activeElement).toBe(view.getByRole('heading', {name:'Forum space'})));
  expect(view.queryByRole('button', {name:'First topic Open'})).toBeNull();
  await clickReady(view, 'Previous topics');
  await view.findByRole('button', {name:'First topic Open'});
});
