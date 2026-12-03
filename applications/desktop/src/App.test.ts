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
