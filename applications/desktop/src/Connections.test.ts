import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { invoke } from '@tauri-apps/api/core';
import App from './App.svelte';
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });
const connection = (id: string) => ({ id, origin:`https://${id}.example`, node_id:id, community_id:id, principal_id:id, remembered:true, storage_pending:false, removing:false });
function fixture() {
  let records = [connection('one'), connection('two')];
  const pending = new Map<string, (value: unknown) => void>();
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    const a = args as { connection: string; request: Record<string, unknown>; command: Record<string, unknown> };
    if (command === 'connections') {
      if (a.command.op === 'list') return records;
      if (a.command.op === 'remove') { records = records.filter(c => c.id !== a.command.id); return { warning:'' }; }
      if (a.command.op === 'inspect') return { node_id:'node', community_id:'community', protocol_version:1, capabilities:['chat'] };
      if (a.command.op === 'join') throw { code:'CredentialStorage', message:'Unlock your Linux keyring and try again, or explicitly choose session-only enrollment.' };
    }
    const id = a.connection;
    if (id === 'local') throw { code:'Unavailable' };
    const c = { id:'same-id', scope_id:'same-id', title:`${id} chat`, kind:'channel', role:'member' };
    switch (a.request.op) {
      case 'begin': return `cursor-${id}`;
      case 'settings': return { profile:{ principal_id:id, kind:'human', display_name:id, avatar:'circle' }, revision:1, timezone:'UTC', theme:'light', notification_level:'all' };
      case 'chats': return { items:[{ channel:c }], next_cursor:'' };
      case 'spaces': case 'messages': case 'activity': return { items:[], next_cursor:'' };
      case 'conversation': return c;
      case 'conversation_preferences': return { revision:1, muted:false };
      case 'notifications': return { attention_count:0 };
      case 'changes': return { items:[], cursor:`cursor-${id}` };
      case 'send': return new Promise(resolve => pending.set(id, resolve));
      default: return null;
    }
  });
  return pending;
}
it('keeps drafts, pending sends and identical object IDs inside their community', async () => {
  const pending = fixture();
  const view = render(App);
  await fireEvent.click(await view.findByRole('button', { name:/one.example/ }));
  await fireEvent.click(await view.findByRole('button', { name:'# one chat' }));
  const first = await view.findByLabelText('Message');
  await waitFor(() => expect((first as HTMLTextAreaElement).disabled).toBe(false));
  await fireEvent.input(first, { target:{ value:'Only for one' } });
  await fireEvent.click(view.getByRole('button', { name:'Send message' }));
  await waitFor(() => expect(pending.has('one')).toBe(true));
  await fireEvent.click(view.getByRole('button', { name:/two.example/ }));
  await fireEvent.click(await view.findByRole('button', { name:'# two chat' }));
  const second = await view.findByRole('textbox', { name:'Message' }) as HTMLTextAreaElement;
  await waitFor(() => expect(second.disabled).toBe(false));
  expect(second.value).toBe('');
  await fireEvent.input(second, { target:{ value:'Only for two' } });
  pending.get('one')!(null);
  await waitFor(() => expect((first as HTMLTextAreaElement).value).toBe(''));
  expect(second.value).toBe('Only for two');
  const sends = vi.mocked(invoke).mock.calls.filter(([, args]) => (args as any)?.request?.op === 'send');
  expect(sends).toHaveLength(1);
  expect(sends[0][1]).toMatchObject({ connection:'one', request:{ id:'same-id', text:'Only for one' } });
});
it('destroys a removed workspace while an outstanding response stays isolated', async () => {
  const pending = fixture(); const view = render(App);
  await fireEvent.click(await view.findByRole('button', { name:/one.example/ }));
  await fireEvent.click(await view.findByRole('button', { name:'# one chat' }));
  await waitFor(() => expect((view.getByRole('textbox', { name:'Message' }) as HTMLTextAreaElement).disabled).toBe(false));
  await fireEvent.input(view.getByRole('textbox', { name:'Message' }), { target:{ value:'Pending removal' } });
  await fireEvent.click(view.getByRole('button', { name:'Send message' }));
  await waitFor(() => expect(pending.has('one')).toBe(true));
  await fireEvent.click(view.getByRole('button', { name:'Remove community' }));
  await waitFor(() => expect(view.queryByRole('button', { name:/one.example/ })).toBeNull());
  pending.get('one')!(null);
  await fireEvent.click(view.getByRole('button', { name:/two.example/ }));
  expect(view.queryByText('Pending removal')).toBeNull();
  expect(view.queryByText('Message saved.')).toBeNull();
});
it('requires identity inspection and an explicit storage choice, without silently retrying enrollment', async () => {
  fixture(); const view = render(App);
  await fireEvent.click(view.getByRole('button', { name:'Add community' }));
  expect(view.queryByLabelText('Invitation secret')).toBeNull();
  await fireEvent.input(view.getByLabelText('Community address'), { target:{ value:'https://three.example' } });
  await fireEvent.click(view.getByRole('button', { name:'Inspect community' }));
  await fireEvent.input(await view.findByLabelText('Invitation secret'), { target:{ value:'test-invitation' } });
  await fireEvent.click(view.getByRole('button', { name:'Accept identity and join' }));
  await view.findByText(/Unlock your Linux keyring/);
  const joins = vi.mocked(invoke).mock.calls.filter(([, args]) => (args as any)?.command?.op === 'join');
  expect(joins).toHaveLength(1);
  expect(joins[0][1]).toMatchObject({ command:{ node_id:'node', community_id:'community', remember:true } });
  await fireEvent.input(view.getByLabelText('Community address'), { target:{ value:'https://different.example' } });
  expect(view.queryByRole('button', { name:'Accept identity and join' })).toBeNull();
});
