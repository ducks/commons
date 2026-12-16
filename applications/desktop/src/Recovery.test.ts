import { afterEach, beforeAll, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import Workspace from './Workspace.svelte';
import SettingsView from './Settings.svelte';
const settings = {profile:{principal_id:'p',kind:'human',display_name:'Alice',avatar:'circle'},revision:1,timezone:'UTC',theme:'light',notification_level:'all'};
beforeAll(() => { HTMLElement.prototype.scrollIntoView = vi.fn(); });
afterEach(() => { cleanup(); vi.useRealTimers(); });
it.each([
  ['Unauthenticated','Your session needs replacing','Recover account'],
  ['CredentialStorage','Unlock your Linux keyring','Retry after unlocking'],
  ['AccessDenied','Your access changed','Reload available conversations'],
  ['IdentityMismatch','Community identity changed','View connection settings'],
  ['TlsFailure','Certificate could not be verified','View connection settings'],
  ['ProtocolMismatch','Community update required','View connection settings'],
])('gives %s a specific recovery action', async (code,title,label) => {
  const request = vi.fn().mockRejectedValue({code,message:'Request rejected'}), onrecover = vi.fn();
  const view = render(Workspace,{remote:true,client:{request,page:vi.fn()},onrecover});
  await view.findByRole('heading',{name:title});
  expect(view.queryByText('Request rejected')).toBeNull();
  expect(view.queryByText(/preserve keys/)).toBeNull();
  const action = view.getByRole('button',{name:label});
  await waitFor(()=>expect((action as HTMLButtonElement).disabled).toBe(false));
  await fireEvent.click(action);
  if (['Unauthenticated','IdentityMismatch','TlsFailure','ProtocolMismatch'].includes(code)) {
    expect(onrecover).toHaveBeenCalledOnce(); expect(request).toHaveBeenCalledTimes(1);
  } else await waitFor(()=>expect(request).toHaveBeenCalledTimes(2));
});
it('pauses manual and background requests while retaining a rate-limited draft', async () => {
  vi.useFakeTimers({toFake:['Date','setInterval','clearInterval']});
  let limited = false;
  const conversation = {id:'c',scope_id:'c',title:'Chat',kind:'channel',role:'member'};
  const request = vi.fn(async (op:string) => {
    if (op==='send' && limited) throw {code:'RateLimited',message:'Wait',retry_after_seconds:2};
    if (op==='settings') return settings;
    if (op==='begin') return 'cursor';
    if (op==='conversation') return conversation;
    if (op==='message_window') return {items:[],has_older:false,has_newer:false};
    if (op==='changes') return {items:[],cursor:'cursor'};
    if (op==='notifications') return {attention_count:0};
    if (op==='conversation_preferences') return {revision:1,muted:false};
    return null;
  });
  const page = vi.fn(async(op:string)=>({items:op==='chats'?[{channel:conversation}]:[],next_cursor:''}));
  const view = render(Workspace,{client:{request:request as any,page:page as any}});
  await fireEvent.click(await view.findByRole('button',{name:'# Chat'}));
  const composer = await view.findByLabelText('Message') as HTMLTextAreaElement;
  await waitFor(()=>expect(composer.disabled).toBe(false));
  await fireEvent.input(composer,{target:{value:'Keep this draft'}});
  limited = true; await fireEvent.click(view.getByRole('button',{name:'Send message'}));
  await view.findByText(/Requests paused. Retry after/);
  const calls = request.mock.calls.length;
  await expect(view.component.activate()).rejects.toMatchObject({code:'RateLimited'});
  await fireEvent.click(view.getByRole('button',{name:'Send message'}));
  await vi.advanceTimersByTimeAsync(1500);
  expect(request).toHaveBeenCalledTimes(calls);
  expect(composer.value).toBe('Keep this draft');
  limited = false; await vi.advanceTimersByTimeAsync(1000);
  await fireEvent.click(view.getByRole('button',{name:'Send message'}));
  await waitFor(()=>expect(composer.value).toBe(''));
});
it('keeps conflicting settings edits, requires reload confirmation and chooses a supported timezone', async () => {
  const reload = vi.fn(), saveProfile = vi.fn().mockRejectedValue({code:'Conflict'}), savePreferences = vi.fn().mockResolvedValue({...settings,revision:2}), searchTimezones = vi.fn().mockResolvedValue(['America/New_York']);
  const view = render(SettingsView,{settings,busy:false,reload,saveProfile,savePreferences,searchTimezones});
  const name = view.getByLabelText('Display name') as HTMLInputElement;
  await fireEvent.input(name,{target:{value:'My edit'}});
  await fireEvent.submit(view.getByRole('button',{name:'Save profile'}).closest('form')!);
  await view.findByText(/Settings changed in another client/);
  await waitFor(()=>expect(document.activeElement?.textContent).toContain('Your edits are kept'));
  expect(name.value).toBe('My edit');
  await fireEvent.click(view.getByRole('button',{name:'Reload saved settings'}));
  expect(reload).not.toHaveBeenCalled();
  await fireEvent.click(view.getByRole('button',{name:'Keep editing settings'}));
  expect(name.value).toBe('My edit');
  await fireEvent.input(view.getByLabelText('Search timezones'),{target:{value:'New York'}});
  await fireEvent.click(view.getByRole('button',{name:'Find timezones'}));
  await fireEvent.change(await view.findByLabelText('Matching timezones'),{target:{value:'America/New_York'}});
  await fireEvent.submit(view.getByRole('button',{name:'Save preferences'}).closest('form')!);
  expect(searchTimezones).toHaveBeenCalledWith('New_York');
  expect(savePreferences).toHaveBeenCalledWith(1,'America/New_York','light','all');
  await fireEvent.click(view.getByRole('button',{name:'Reload saved settings'}));
  await fireEvent.click(view.getByRole('button',{name:'Confirm reload settings'}));
  expect(reload).toHaveBeenCalledOnce();
});
