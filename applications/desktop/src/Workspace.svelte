<script lang="ts">
import { onMount, tick } from 'svelte';
import { request as localRequest, page as localPage } from './api';
let { scope = 'local', client = { request: localRequest, page: localPage }, active = true, remote = false, onstatus = (_connected: boolean, _notice: string) => {}, ontheme = (_theme: string) => {}, onidentity = (_name: string) => {}, onrecover = () => {} }: { scope?: string; client?: { request: typeof localRequest; page: typeof localPage }; active?: boolean; remote?: boolean; onstatus?: (connected: boolean, notice: string) => void; ontheme?: (theme: string) => void; onidentity?: (name: string) => void; onrecover?: () => void } = $props();
const composerId = $derived('composer-' + scope);
const headingId = $derived('heading-' + scope);
async function request<T>(op: string, fields: Record<string, unknown> = {}): Promise<T> {
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  checkCooldown();
  let result: T;
  try { result = await client.request<T>(op, fields); } catch (cause) { cooldown(cause); throw cause; }
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  return result;
}
async function page<T>(op: string, fields: Record<string, unknown> = {}, cursor = '') {
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  checkCooldown();
  let result: Awaited<ReturnType<typeof client.page<T>>>;
  try { result = await client.page<T>(op, fields, cursor); } catch (cause) { cooldown(cause); throw cause; }
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  return result;
}
import { content } from './content';
import { guidance, cooldownSeconds } from './recovery';
import Message from './Message.svelte';
import { Drafts, submitShortcut } from './drafts';
import SettingsView from './Settings.svelte';
import type { Settings, Chat, Space, Topic, Conversation, Envelope, Profile, Mute, Attention, Activity, Changes, Failure } from './types';
import './style.css';
let settings = $state<Settings>();
let connected = $state(false), busy = $state(false), error = $state(''), notice = $state('');
let tab = $state<'chat' | 'forum' | 'settings'>('chat');
let chats = $state<Chat[]>([]), spaces = $state<Space[]>([]), topics = $state<Topic[]>([]);
let chatCursor = $state(''), spaceCursor = $state(''), topicCursor = $state('');
let space = $state<Space>(), selected = $state<Conversation>(), topic = $state<Topic>();
let messages = $state<Envelope[]>([]), profiles = $state<Record<string, Profile>>({});
let attention = $state<Record<string, Attention>>({}), activity = $state<Activity[]>([]), mute = $state<Mute>();
let activityUnavailable = $state(false);
type WindowPosition = { direction: 'latest' | 'before' | 'after'; anchor: number };
let position = $state<WindowPosition>({ direction:'latest', anchor:0 });
let hasOlder = $state(false), hasNewer = $state(false), messagesLoaded = $state(false);
const locations = new Map<string, { id: string; position: WindowPosition }>();
let chatHistory = $state<string[]>([]), spaceHistory = $state<string[]>([]), topicHistory = $state<string[]>([]);
let draft = $state(''), mentions = $state(''), reply = $state(''), editing = $state<Envelope>();
type NewMessage = { draft:string; mentions:string; reply:string };
type SavedDraft = NewMessage & { editing?:Envelope; newMessage?:NewMessage; title:string; opening:string; editUnknown:boolean };
const drafts = new Drafts<SavedDraft>();
let newMessage = $state<NewMessage>(), preview = $state(''), composeStatus = $state('');
let editUnknown = $state(false), composing = false, discardOpen = $state(false), reloadOpen = $state(false);
let hideTarget = $state<Envelope>();
let pendingError = $state('');
async function confirmation(kind: 'discard' | 'reload' | 'hide', target?:Envelope) {
  if (busy) return;
  discardOpen = kind === 'discard'; reloadOpen = kind === 'reload'; hideTarget = kind === 'hide' ? target : undefined;
  await tick(); document.getElementById('confirmation-' + scope)?.focus();
}
async function keepDraft() {
  discardOpen = false; reloadOpen = false; hideTarget = undefined;
  await tick(); (document.getElementById(composerId) || document.getElementById(headingId))?.focus();
}
function key(id: string, kind = 'message') { return JSON.stringify([scope, settings?.profile.principal_id, kind, id]); }
function storeCurrent() {
  if (!settings) return;
  const id = selected?.id || (createOpen ? space?.id : undefined);
  if (!id) return;
  const storageKey = key(id, selected ? 'message' : 'topic');
  if (!(draft || mentions || reply || editing || title || opening || newMessage?.draft)) { drafts.delete(storageKey); return; }
  drafts.save(storageKey, { draft, mentions, reply, editing, newMessage, title:selected ? '' : title, opening:selected ? '' : opening, editUnknown });
}
async function restoreCurrent() {
  if (!settings || (!selected && tab !== 'forum')) return;
  const id = selected?.id || space?.id;
  const saved = id && drafts.get(key(id, selected ? 'message' : 'topic'));
  if (saved) {
    ({ draft, mentions, reply, editing, newMessage, title, opening, editUnknown } = saved);
    if (!selected) createOpen = true;
    if (editing) composeStatus = editUnknown ? 'Edit outcome unknown. Reload the saved message before editing again.' : 'Editing an existing message. Your new-message draft is kept separately.';
  }
  await refreshPreview();
}
async function refreshPreview() {
  preview = '';
  if (!reply || !selected) return;
  try {
    const referenced = await request<Envelope>('message', {id:reply});
    if (referenced.base.conversation_id !== selected.id || !content(referenced).editable) { preview = 'Referenced message unavailable.'; return; }
    const author = await request<Profile>('profile', {id:referenced.base.author_id});
    preview = `${author.display_name}: ${content(referenced).text.slice(0,240)}`;
  } catch (cause) {
    if (['NotFound', 'InvalidInput'].includes((cause as Failure).code)) preview = 'Referenced message unavailable.';
    else throw cause;
  }
}
function restoreNewMessage() {
  const saved = newMessage;
  editing = undefined; newMessage = undefined; editUnknown = false;
  draft = saved?.draft || ''; mentions = saved?.mentions || ''; reply = saved?.reply || '';
}
async function discardDraft() {
  await action(async () => {
    if (selected) {
      if (editing) restoreNewMessage(); else { draft = ''; mentions = ''; reply = ''; }
      drafts.delete(key(selected.id));
      await refreshPreview();
    } else if (space) { drafts.delete(key(space.id,'topic')); title = ''; opening = ''; createOpen = false; }
    discardOpen = false; reloadOpen = false; composeStatus = 'Draft discarded.';
  });
  await tick(); (document.getElementById(composerId) || document.getElementById(headingId))?.focus();
}
async function reloadEdit() {
  if (!editing || !selected) return;
  await action(async () => {
    const saved = await request<Envelope>('message', {id:editing!.base.id});
    if (saved.base.conversation_id !== selected!.id || !content(saved).editable) { composeStatus = 'This message is unavailable. Copy or discard your edit.'; return; }
    editing = saved; draft = content(saved).text; editUnknown = false; reloadOpen = false; composeStatus = 'Saved revision loaded.';
  });
  await tick(); document.getElementById(composerId)?.focus();
}
function keyboard(event: KeyboardEvent, topicForm = false) {
  if (submitShortcut(event, composing)) { event.preventDefault(); if (topicForm) openTopic(); else send(); }
}
let title = $state(''), opening = $state(''), createOpen = $state(false), settingsKey = $state(0);
let chatPage = $state(''), spacePage = $state(''), topicPage = $state('');
let cursor = '', generation = 0, stopped = false, refreshing = false;
let retryAt = $state(0), now = $state(Date.now()), failureCode = $state('');
const waiting = $derived(now < retryAt);
const recovery = $derived(guidance(failureCode, remote));
function cooldown(cause: unknown) {
  const failure = cause as Failure;
  if (failure.code === 'RateLimited') { retryAt = Math.max(retryAt, Date.now() + cooldownSeconds(failure) * 1000); now = Date.now(); }
}
function checkCooldown() {
  if (Date.now() < retryAt) throw { code:'RateLimited', message:'Wait until the retry time.', retry_after_seconds:Math.ceil((retryAt-Date.now())/1000) };
}

let retrySend = $state<{ id: string; key: string; text: string; reply: string; chat: boolean; mentions: string[]; principal:string; destination:string }>();
let retryTopic = $state<{ space: string; title: string; text: string; key: string; principal:string; destination:string }>();
const seen = new Set<string>();
function clearView() {
  selected = undefined; topic = undefined; messages = []; profiles = {}; mute = undefined; activity = []; activityUnavailable = false;
  draft = ''; mentions = ''; reply = ''; editing = undefined; newMessage = undefined; preview = ''; composeStatus = ''; editUnknown = false; discardOpen = false; reloadOpen = false; hideTarget = undefined; composing = false; title = ''; opening = ''; createOpen = false; position = { direction:'latest', anchor:0 }; hasOlder = false; hasNewer = false; messagesLoaded = false;
}
function clearPrivate() {
  drafts.clear(); generation++; clearView(); chats = []; spaces = []; topics = []; attention = {}; space = undefined;
  chatPage = ''; spacePage = ''; topicPage = ''; chatHistory = []; spaceHistory = []; topicHistory = []; locations.clear();
  settings = undefined; createOpen = false; title = ''; opening = ''; notice = ''; seen.clear();
}
function failed(cause: unknown) {
  const failure = cause as Failure;
  if (stopped || failure.code === 'Cancelled') return;
  failureCode = failure.code || 'Unavailable';
  if (failure.code === 'RateLimited') { cooldown(failure); error = 'Community request limit reached. Requests are paused until the retry time.'; return; }
  if (['AccessDenied', 'Unauthenticated', 'IdentityMismatch', 'ProtocolMismatch', 'CredentialStorage', 'TlsFailure', 'ReplacementPending'].includes(failure.code)) {
    clearPrivate(); retrySend = undefined; retryTopic = undefined; connected = false; cursor = '';
    error = failure.code === 'AccessDenied' ? 'Access changed. Private views were cleared. Reconnect to load what you can access.' : failure.message;
  } else if (!failure.code || ['Unavailable', 'InvalidResponse', 'Redirect'].includes(failure.code)) {
    clearPrivate(); connected = false; cursor = '';
    error = 'Disconnected. Private views were cleared. Reconnect when the service is available.';
  } else if (failure.code === 'Conflict') {
    error = 'This changed in another client. Reload the saved version before editing again.';
  } else if (failure.code === 'TopicClosed') {
    error = 'This topic is closed. Your reply was not sent.';
  } else error = failure.message || String(cause);
}
async function action<T>(work: () => Promise<T>): Promise<T | undefined> {
  if (busy || Date.now() < retryAt) return;
  busy = true; error = ''; notice = '';
  while (refreshing) await new Promise(resolve => setTimeout(resolve, 20));
  try { return await work(); } catch (cause) { failed(cause); } finally { busy = false; }
}
async function loadSettings() {
  const result = await request<Settings>('settings');
  if (settings && settings.profile.principal_id !== result.profile.principal_id)
    throw {code:'Unauthenticated',message:'The active account changed. Private drafts were cleared; reconnect.'};
  return result;
}
async function loadLists(chat = chatPage, forum = spacePage) {
  const c = await page<Chat>('chats', {}, chat); const s = await page<Space>('spaces', {}, forum);
  const counts: Record<string, Attention> = {};
  for (const item of c.items) counts[item.channel.id] = await request('notifications', { id: item.channel.id });
  chats = c.items; chatCursor = c.next_cursor; spaces = s.items; spaceCursor = s.next_cursor; attention = counts;
}
async function connect() {
  await action(async () => {
    clearPrivate(); cursor = await request<string>('begin');
    settings = await loadSettings(); await loadLists(); connected = true; failureCode = ''; settingsKey++;
  });
}
async function loadMessages(target: WindowPosition = position) {
  if (!selected) return;
  const id = selected.id, epoch = generation;
  const result = await request<{ items: Envelope[]; has_older: boolean; has_newer: boolean }>('message_window', { id, ...target });
  const authors: Record<string, Profile> = {};
  for (const author of new Set(result.items.map(m => m.base.author_id))) authors[author] = await request('profile', { id: author });
  const preferences = await request<Mute>('conversation_preferences', { id });
  if (epoch !== generation || selected?.id !== id) return;
  messages = result.items; hasOlder = result.has_older; hasNewer = result.has_newer; profiles = authors; mute = preferences; messagesLoaded = true;
  await refreshPreview();
  position = target.direction !== 'latest' && messages.length ? { direction:'after', anchor:messages[0].base.position - 1 } : { ...target };
}
async function selectConversation(value: Conversation) {
  await action(async () => {
    storeCurrent(); generation++; clearView(); selected = await request<Conversation>('conversation', { id: value.id });
    if (selected.kind === 'topic') topic = await request<Topic>('topic', { id: selected.id });
    position = { direction:selected.kind === 'channel' ? 'latest' : 'after', anchor:0 };
    await loadMessages(); await restoreCurrent(); await tick(); document.getElementById(headingId)?.focus();
  });
}
async function selectSpace(value: Space) {
  await action(async () => {
    storeCurrent(); generation++; clearView(); space = value; topicPage = ''; topicHistory = []; locations.delete('forum'); const result = await page<Topic>('topics', { space: value.id });
    topics = result.items; topicCursor = result.next_cursor; await restoreCurrent();
  });
}
async function switchTab(value: typeof tab) {
  if (value === tab) return;
  await action(async () => {
    storeCurrent();
    if (selected) locations.set(tab, { id:selected.id, position:{ ...position } });
    else locations.delete(tab);
    generation++; clearView(); tab = value; createOpen = false;
    if (value === 'settings') settingsKey++;
    const saved = locations.get(value);
    if (saved) {
      selected = await request<Conversation>('conversation', { id:saved.id });
      if (selected.kind === 'topic') topic = await request<Topic>('topic', { id:selected.id });
      position = { ...saved.position }; await loadMessages();
    }
    if (value === 'forum' && !saved && space) { const result = await page<Topic>('topics', {space:space.id}, topicPage); topics = result.items; topicCursor = result.next_cursor; }
    if (value !== 'settings') await restoreCurrent();
  });
}
async function navigateMessages(direction: 'latest' | 'before' | 'after') {
  await action(async () => {
    const target = { direction, anchor:direction === 'latest' ? 0 : direction === 'before' ? messages[0].base.position : messages.at(-1)!.base.position };
    messagesLoaded = false; await loadMessages(target);
  });
}
async function navigateList(kind: 'chat' | 'space' | 'topic', direction: 'next' | 'previous' | 'first') {
  await action(async () => {
    const current = kind === 'chat' ? chatPage : kind === 'space' ? spacePage : topicPage;
    const next = kind === 'chat' ? chatCursor : kind === 'space' ? spaceCursor : topicCursor;
    let history = kind === 'chat' ? chatHistory : kind === 'space' ? spaceHistory : topicHistory;
    const target = direction === 'next' ? next : direction === 'previous' ? history.at(-1) || '' : '';
    history = direction === 'next' ? [...history, current].slice(-100) : direction === 'previous' ? history.slice(0,-1) : [];
    if (kind === 'chat') { await loadLists(target, spacePage); chatPage = target; chatHistory = history; }
    else if (kind === 'space') { await loadLists(chatPage, target); spacePage = target; spaceHistory = history; }
    else if (space) { const p = await page<Topic>('topics', { space:space.id }, target); topics = p.items; topicCursor = p.next_cursor; topicPage = target; topicHistory = history; }
  });
}
export async function activate() {
  checkCooldown();
  if (busy) throw { code:'Busy', message:'This community is finishing an action. Try switching again shortly.' };
  if (!connected) { await connect(); return; }
  while (refreshing) await new Promise(resolve => setTimeout(resolve,20));
  refreshing = true;
  try {
    settings = await loadSettings();
    await loadLists();
    if (space) { const p = await page<Topic>('topics', { space:space.id }, topicPage); topics = p.items; topicCursor = p.next_cursor; }
    if (selected) {
      selected = await request<Conversation>('conversation', { id:selected.id });
      if (selected.kind === 'topic') topic = await request<Topic>('topic', { id:selected.id });
      await loadMessages();
    }
  } catch (cause) { clearPrivate(); connected = false; failed(cause); }
  finally { refreshing = false; }
}
function unknown(cause: unknown) { return !(cause as Failure).code || ['Unavailable','InvalidResponse','Redirect'].includes((cause as Failure).code); }
function sendFailure(cause: unknown, edit = false) {
  const code = (cause as Failure).code;
  return unknown(cause) ? (edit ? 'Edit outcome unknown. Reload the saved message before editing again.' : 'Outcome unknown. Retry the original attempt below; it may already be saved.')
    : code === 'Conflict' ? 'Edit rejected: the saved revision changed. Copy your work, then reload or discard this edit.'
    : code === 'TopicClosed' ? 'Reply rejected: this topic is closed. Your draft is kept; copy it or wait for reopening.'
    : code === 'RateLimited' ? 'Not sent: the community request limit was reached. Wait before trying again.'
    : `Not saved: ${(cause as Failure).message || code}. Your draft is kept while access remains valid.`;
}
async function send() {
  if (!selected || !draft.trim() || composing || editUnknown || (!editing && (retrySend || retryTopic || topic?.closed))) return;
  await action(async () => {
    const id = selected!.id;
    pendingError = ''; composeStatus = editing ? 'Saving edit…' : 'Sending…';
    const wasEdit = !!editing;
    try {
      if (editing) await request('edit', { id:editing.base.id, revision:editing.base.revision, text:draft });
      else {
        retrySend = { id, text:draft, reply, chat:selected!.kind === 'channel', mentions:mentions.split(/[\s,]+/).filter(Boolean), key:crypto.randomUUID(), principal:settings!.profile.principal_id, destination:selected!.title };
        const {principal: _principal, destination: _destination, ...payload} = retrySend;
        await request('send', payload); retrySend = undefined;
      }
    } catch (cause) {
      if (!wasEdit && !unknown(cause)) retrySend = undefined;
      if (wasEdit && unknown(cause)) editUnknown = true;
      composeStatus = sendFailure(cause, wasEdit); throw cause;
    }
    drafts.delete(key(id));
    if (wasEdit) restoreNewMessage(); else { draft = ''; mentions = ''; reply = ''; }
    composeStatus = wasEdit ? 'Edit saved.' : 'Message saved.';
    await loadMessages(); notice = 'Message saved.';
  });
}
async function retryPending() {
  if (!connected) return;
  await action(async () => {
    pendingError = '';
    if (retrySend) {
      const pending = retrySend;
      if (pending.principal !== settings?.profile.principal_id) { retrySend = undefined; throw {code:'Unauthenticated',message:'Pending attempt belongs to a different account.'}; }
      await request('conversation', { id:pending.id });
      const {principal: _principal, destination: _destination, ...payload} = pending;
      try { await request('send', payload); retrySend = undefined; }
      catch (cause) { pendingError = 'Retry failed. The original outcome remains unconfirmed: ' + ((cause as Failure).message || (cause as Failure).code); throw cause; }
    }
    if (retryTopic) {
      const pending = retryTopic;
      if (pending.principal !== settings?.profile.principal_id) { retryTopic = undefined; throw {code:'Unauthenticated',message:'Pending attempt belongs to a different account.'}; }
      const {principal: _principal, destination: _destination, ...payload} = pending;
      try { await request('open_topic', payload); retryTopic = undefined; }
      catch (cause) { pendingError = 'Retry failed. The original outcome remains unconfirmed: ' + ((cause as Failure).message || (cause as Failure).code); throw cause; }
    }
    notice = 'Pending action confirmed. Open the conversation to view it.';
    if (selected) await loadMessages();
  });
}
async function openTopic() {
  if (!space || !title.trim() || !opening.trim() || composing || retryTopic || retrySend) return;
  await action(async () => {
    pendingError = ''; composeStatus = 'Creating topic…';
    retryTopic = { space:space!.id, title, text:opening, key:crypto.randomUUID(), principal:settings!.profile.principal_id, destination:space!.title };
    const {principal: _principal, destination: _destination, ...payload} = retryTopic;
    let result: {topic:Topic};
    try { result = await request('open_topic', payload); retryTopic = undefined; }
    catch (cause) { if (!unknown(cause)) retryTopic = undefined; composeStatus = sendFailure(cause); throw cause; }
    drafts.delete(key(space!.id,'topic'));
    title = ''; opening = ''; createOpen = false; selected = result.topic.conversation; topic = result.topic; position = { direction:'after', anchor:0 }; messagesLoaded = false;
    const list = await page<Topic>('topics', { space:space!.id }, topicPage); topics = list.items; topicCursor = list.next_cursor;
    await loadMessages(); composeStatus = 'Topic created.';
  });
}
async function composeReply(message: Envelope) {
  await action(async () => {
    if (editing) { composeStatus = 'Finish or discard your edit before replying.'; return; }
    reply = message.base.id; await refreshPreview(); document.getElementById(composerId)?.focus();
  });
}
async function editMessage(message: Envelope) {
  await action(async () => {
    if (editing) { composeStatus = 'Finish or discard the current edit first.'; return; }
    storeCurrent();
    const saved = await request<Envelope>('message', {id:message.base.id});
    if (!content(saved).editable) { composeStatus = 'This message is unavailable for editing.'; return; }
    newMessage = {draft,mentions,reply}; editing = saved; draft = content(saved).text; reply = ''; mentions = ''; preview = '';
    composeStatus = 'Editing an existing message. Your new-message draft is kept separately.';
    document.getElementById(composerId)?.focus();
  });
}
function hideMessage(message: Envelope) { confirmation('hide', message); }
async function confirmHide() {
  if (!hideTarget) return;
  await action(async () => { await request('hide', {id:hideTarget!.base.id,revision:hideTarget!.base.revision}); hideTarget = undefined; await loadMessages(); await tick(); document.getElementById(headingId)?.focus(); });
}
async function searchTimezones(search: string) {
  try { return await request<string[]>('timezones', {search}); }
  catch (cause) {
    if (['AccessDenied','Unauthenticated','IdentityMismatch','TlsFailure','ProtocolMismatch','CredentialStorage','Unavailable'].includes((cause as Failure).code)) failed(cause);
    throw cause;
  }
}
async function saveSettings(op: string, fields: Record<string, unknown>): Promise<Settings> {
  if (busy) throw {code:'Busy',message:'Wait for the current request to finish.'};
  checkCooldown(); busy = true;
  while (refreshing) await new Promise(resolve => setTimeout(resolve,20));
  try { const saved = await request<Settings>(op, fields); settings = saved; return saved; }
  catch (cause) { if (!['Conflict','InvalidInput'].includes((cause as Failure).code)) failed(cause); throw cause; }
  finally { busy = false; }
}
async function saveProfile(revision: number, name: string, avatar: string) {
  return saveSettings('save_profile', {revision,name,avatar});
}
async function savePreferences(revision: number, timezone: string, theme: string, level: string) {
  return saveSettings('save_preferences', {revision,timezone,theme,level});
}
async function poll() {
  if (!connected || busy || refreshing || stopped || Date.now() < retryAt) return;
  refreshing = true;
  if (failureCode === 'RateLimited') { failureCode = ''; error = ''; }
  try {
    // Serialize bounded catch-up batches. Never queue overlapping polls.
    const changes = await request<Changes>('changes', { cursor });
    cursor = changes.cursor;
    if (changes.items.some(c => c.kind === 'access_lost')) {
      clearPrivate(); retrySend = undefined; retryTopic = undefined; connected = false; cursor = '';
      failureCode = 'AccessDenied'; error = 'Access changed. Private views were cleared. Reload to continue.'; return;
    }
    if (changes.items.some(c => c.kind === 'settings_changed')) settings = await loadSettings();
    await loadLists();
    if (space) {
      const list = await page<Topic>('topics', { space: space.id }, topicPage); topics = list.items; topicCursor = list.next_cursor;
    }
    if (selected) {
      // Reauthorize even when a journal marker was lost or no content changed.
      selected = await request<Conversation>('conversation', { id: selected.id });
      if (selected.kind === 'topic') topic = await request<Topic>('topic', { id: selected.id });
      if (changes.items.some(c => c.conversation_id === selected?.id || c.kind === 'settings_changed')) await loadMessages();
      if (selected.kind === 'channel' && active) {
        try {
          await request('presence', { id: selected.id, present: true });
          await request('typing', { id: selected.id, typing: !!draft.trim() && Date.now() - typingAt < 4000 });
          const result = await page<Activity>('activity', { id: selected.id }); activity = result.items;
          activityUnavailable = false;
        } catch (cause) {
          if ((cause as Failure).code === 'AccessDenied') throw cause;
          // Live activity is optional and can be disabled independently of content.
          activity = []; activityUnavailable = true;
        }
      }
    }
    for (const change of changes.items) {
      if (change.kind !== 'message_changed' || seen.has(change.message_id)) continue;
      seen.add(change.message_id); if (seen.size > 1000) seen.delete(seen.values().next().value!);
      const decision = await request<{ notify: boolean }>('should_notify', { id: change.message_id });
      if (decision.notify) notice = 'New activity in your conversations.';
    }
  } catch (cause) {
    if (['ResyncRequired', 'InvalidCursor'].includes((cause as Failure).code)) {
      clearPrivate(); connected = false; cursor = ''; error = 'Sync history expired. Reconnect to rebuild your views.';
    } else failed(cause);
  } finally { refreshing = false; }
}
$effect(() => { onstatus(connected, notice); ontheme(settings?.theme || 'system'); onidentity(settings?.profile.display_name || ''); });
let typingAt = 0;
function typing() { typingAt = Date.now(); if (!editing) composeStatus = ''; }
onMount(() => {
  connect(); const interval = setInterval(poll, 1500); const clock = setInterval(() => { if (now < retryAt) now = Date.now(); }, 500);
  return () => { stopped = true; generation++; clearInterval(interval); clearInterval(clock); };
});
</script>

<div class="app" data-theme={settings?.theme || 'system'}>
  <header class="topbar"><div class="brand"><span class="mark" aria-hidden="true">c</span><strong>Commons</strong><span class="muted">A place to work together</span></div>
    <span class:online={connected} class="connection" role="status">{connected ? 'Connected' : 'Disconnected'}</span>
  </header>
  <nav class="tabs" aria-label="Applications">
    {#each ['chat', 'forum', 'settings'] as item}<button aria-current={tab === item ? 'page' : undefined} disabled={!connected || busy || waiting} onclick={() => switchTab(item as typeof tab)}>{item === 'chat' ? 'Chat' : item === 'forum' ? 'Forum' : 'Settings'}</button>{/each}
    {#if settings}<span class="identity">{settings.profile.display_name} <small>{settings.profile.kind}</small></span>{/if}
  </nav>
  {#if error}<div class="banner error" role="alert">{error}</div>{/if}
  {#if waiting}<div class="banner" role="status">Requests paused. Retry after {new Date(retryAt).toLocaleTimeString()} <span aria-hidden="true">({Math.ceil((retryAt-now)/1000)} seconds)</span>.</div>{/if}
  {#if notice}<div class="banner" role="status">{notice}<button aria-label="Dismiss notice" onclick={() => notice = ''}>Dismiss</button></div>{/if}
  {#if retrySend || retryTopic}<section class="banner" aria-label="Pending attempt"><div><strong>{busy ? 'Confirming attempt…' : 'Outcome unknown'}</strong><p>The attempt may already be saved. Retry confirms its original content and request key; it does not send your current draft.</p><p>{retrySend?.destination || retryTopic?.destination}: {(retrySend?.text || retryTopic?.text || '').slice(0,240)}</p><button disabled={busy || !connected || waiting} onclick={retryPending}>Retry pending action</button>{#if pendingError}<p role="alert">{pendingError}</p>{/if}{#if !connected}<p>Reconnect to confirm this attempt.</p>{/if}</div></section>{/if}
  {#if discardOpen}<section class="banner" id={'confirmation-' + scope} tabindex="-1" role="alert"><div><p>Discard this {editing ? 'edit' : 'draft'}? This cannot be undone. A pending server attempt cannot be cancelled here.</p><button disabled={busy || waiting} onclick={discardDraft}>Confirm discard</button><button disabled={busy || waiting} onclick={keepDraft}>Keep draft</button></div></section>{/if}
  {#if reloadOpen}<section class="banner" id={'confirmation-' + scope} tabindex="-1" role="alert"><div><p>Replace your edit text with the saved version? Copy your unsent changes first.</p><button disabled={busy || waiting} onclick={reloadEdit}>Confirm reload</button><button disabled={busy || waiting} onclick={keepDraft}>Keep editing</button></div></section>{/if}
  {#if hideTarget}<section class="banner" id={'confirmation-' + scope} tabindex="-1" role="alert"><div><p>Hide this message for everyone? Commons has no undo for hiding.</p><button disabled={busy || waiting} onclick={confirmHide}>Confirm hide</button><button disabled={busy || waiting} onclick={keepDraft}>Keep message</button></div></section>{/if}
  {#if !connected}
    <main class="welcome"><p class="eyebrow">{remote ? 'YOUR COMMUNITY' : 'YOUR LOCAL WORKSPACE'}</p><h1>{failureCode ? recovery.title : 'Opening your community'}</h1><p>{failureCode ? recovery.message : 'Checking your session and available conversations…'}</p><button class="primary" disabled={busy || waiting} onclick={() => recovery.action === 'settings' && remote ? onrecover() : connect()}>{busy ? 'Connecting…' : recovery.label}</button></main>
  {:else if tab === 'settings' && settings}
    <main>{#key settingsKey}<SettingsView headingId={'settings-title-' + scope} {settings} {active} busy={busy || waiting} {saveProfile} {savePreferences} {searchTimezones} reload={() => action(async () => { settings = await loadSettings(); settingsKey++; await tick(); document.getElementById('settings-title-' + scope)?.focus(); })} />{/key}</main>
  {:else}
    <div class="workspace">
      <aside aria-label={tab === 'chat' ? 'Channels' : 'Forum spaces'}>
        <p class="eyebrow">{tab === 'chat' ? 'CHANNELS' : 'FORUM SPACES'}</p>
        {#if tab === 'chat'}
          {#each chats as chat}<button class="list-item" class:selected={selected?.id === chat.channel.id} aria-current={selected?.id === chat.channel.id ? 'page' : undefined} disabled={busy || waiting} onclick={() => selectConversation(chat.channel)}><span># {chat.channel.title}</span>{#if attention[chat.channel.id]?.attention_count}<span class="count">{attention[chat.channel.id].attention_count}{attention[chat.channel.id].attention_capped ? '+' : ''}</span>{/if}</button>{/each}
          {#if !chats.length}<p class="muted">No channels are available to you yet. Ask an administrator to add you.</p>{/if}
          <div class="pagination"><button disabled={busy || !chatHistory.length || waiting} onclick={() => navigateList('chat','previous')}>Previous channels</button><button disabled={busy || !chatCursor || waiting} onclick={() => navigateList('chat','next')}>Next channels</button>{#if chatPage}<button disabled={busy || waiting} onclick={() => navigateList('chat','first')}>First channels</button>{/if}</div>
        {:else}
          {#each spaces as item}<button class="list-item" class:selected={space?.id === item.id} aria-current={space?.id === item.id ? 'page' : undefined} disabled={busy || waiting} onclick={() => selectSpace(item)}>{item.title}</button>{/each}
          {#if !spaces.length}<p class="muted">No forum spaces are available to you yet. Ask an administrator to add you.</p>{/if}
          <div class="pagination"><button disabled={busy || !spaceHistory.length || waiting} onclick={() => navigateList('space','previous')}>Previous spaces</button><button disabled={busy || !spaceCursor || waiting} onclick={() => navigateList('space','next')}>Next spaces</button>{#if spacePage}<button disabled={busy || waiting} onclick={() => navigateList('space','first')}>First spaces</button>{/if}</div>
        {/if}
        <button class="refresh" disabled={busy || waiting} onclick={() => action(async () => { await loadLists('', ''); chatPage = ''; spacePage = ''; chatHistory = []; spaceHistory = []; if (space) { const p = await page<Topic>('topics', { space: space.id }); topics = p.items; topicCursor = p.next_cursor; topicPage = ''; topicHistory = []; } })}>Refresh lists</button>

      </aside>
      <main class="conversation">
        {#if tab === 'forum' && space && !selected}
          <div class="section-title"><div><p class="eyebrow">FORUM</p><h1 id={headingId} tabindex="-1">{space.title}</h1></div><button class="primary" disabled={busy || waiting} onclick={() => action(async () => { storeCurrent(); createOpen = !createOpen; if (createOpen) await restoreCurrent(); })}>New topic</button></div>
          {#if createOpen}<form class="new-topic" onsubmit={event => { event.preventDefault(); openTopic(); }}><label>Topic title<input disabled={busy} bind:value={title} onkeydown={event => keyboard(event,true)} oncompositionstart={() => composing = true} oncompositionend={() => composing = false} required maxlength="200" /></label><label>Opening message<textarea disabled={busy} bind:value={opening} maxlength="16384" onkeydown={event => keyboard(event,true)} oncompositionstart={() => composing = true} oncompositionend={() => composing = false} required rows="5"></textarea></label><p role="status">{composeStatus}</p><p class="muted">Ctrl+Enter to create. Drafts last only until disconnect or app exit.</p><button type="button" disabled={busy || waiting} onclick={() => confirmation('discard')}>Discard topic draft</button><button class="primary" disabled={busy || !!retryTopic || !!retrySend || waiting}>Create topic</button></form>{/if}
          {#each topics as item}<button class="topic-row" disabled={busy || waiting} onclick={() => selectConversation(item.conversation)}><strong>{item.conversation.title}</strong><span>{item.closed ? 'Closed' : 'Open'}</span></button>{/each}
          {#if !topics.length}<p class="muted">Start the first discussion in this space.</p>{/if}
          <div class="pagination"><button disabled={busy || !topicHistory.length || waiting} onclick={() => navigateList('topic','previous')}>Previous topics</button><button disabled={busy || !topicCursor || waiting} onclick={() => navigateList('topic','next')}>Next topics</button>{#if topicPage}<button disabled={busy || waiting} onclick={() => navigateList('topic','first')}>First topics</button>{/if}</div>
        {:else if selected}
          <div class="section-title"><div><p class="eyebrow">{selected.kind === 'channel' ? 'CHAT' : 'DISCUSSION'}</p><h1 id={headingId} tabindex="-1">{selected.title}</h1></div>
            <div class="toolbar">
              {#if tab === 'forum'}<button disabled={busy || waiting} onclick={() => action(async () => { storeCurrent(); generation++; clearView(); locations.delete('forum'); await restoreCurrent(); await tick(); document.getElementById(headingId)?.focus(); })}>Back to topics</button>{/if}
              {#if mute}<button disabled={busy || waiting} onclick={() => action(async () => { mute = await request<Mute>('mute', { id: selected!.id, revision: mute!.revision, muted: !mute!.muted }); await loadLists(); })}>{mute.muted ? 'Unmute' : 'Mute'}</button>{/if}
              {#if topic && ['owner', 'moderator'].includes(selected.role)}<button disabled={busy || waiting} onclick={() => action(async () => { topic = await request<Topic>('close', { id: selected!.id, revision: topic!.revision, closed: !topic!.closed }); await loadMessages(); })}>{topic.closed ? 'Reopen topic' : 'Close topic'}</button>{/if}
            </div>
          </div>
          {#if topic?.closed}<p class="banner">This topic is closed to new replies.</p>{/if}
          <section class="timeline" aria-label="Messages">
            {#each messages as message (message.base.id)}<Message disabled={busy} {message} profile={profiles[message.base.author_id]} references={messages} {profiles} timezone={settings?.timezone} own={message.base.author_id === settings?.profile.principal_id} moderator={['owner', 'moderator'].includes(selected.role)} onreply={topic?.closed ? undefined : composeReply} onedit={editMessage} onhide={hideMessage} />{/each}
            {#if !messagesLoaded}<p class="empty" role="status">{error ? 'Messages could not be loaded. Choose Latest to retry.' : 'Loading messages…'}</p>{:else if !messages.length}<p class="empty">No messages yet. Say hello.</p>{/if}
          </section>
          <div class="pagination"><button disabled={busy || !hasOlder || !messages.length || waiting} onclick={() => navigateMessages('before')}>Older messages</button><button disabled={busy || !hasNewer || !messages.length || waiting} onclick={() => navigateMessages('after')}>Newer messages</button><button disabled={busy || waiting} onclick={() => navigateMessages('latest')}>Latest</button><button disabled={busy || !messagesLoaded || !messages.length || waiting} onclick={() => action(async () => { await request('read', { id: selected!.id, position: messages.at(-1)!.base.position }); await loadLists(); notice = 'Read through the displayed messages.'; })}>Mark shown messages read</button></div><p class="muted">Earlier messages will also be marked read.</p>
          {#if selected.kind === 'channel'}<p class="activity" aria-live="polite">{activityUnavailable ? 'Live activity unavailable' : activity.filter(a => a.principal_id !== settings?.profile.principal_id && a.typing).length ? 'Someone is typing…' : `${activity.length} present`}</p>{/if}
          <form class="composer" onsubmit={event => { event.preventDefault(); send(); }}>
            {#if editing}<p><strong>Editing message</strong><button disabled={busy || waiting} type="button" onclick={() => confirmation('reload')}>Reload saved message</button></p>{:else if reply}<p class="reply-preview">Replying to {preview || 'Loading reference…'} <button disabled={busy || waiting} type="button" onclick={() => { reply = ''; preview = ''; }}>Remove reply reference</button></p>{/if}
            <p role="status">{composeStatus}</p>
            <label for={composerId}>{editing ? 'Edit message' : 'Message'}</label><textarea disabled={busy} id={composerId} bind:value={draft} oninput={typing} onkeydown={event => keyboard(event)} oncompositionstart={() => composing = true} oncompositionend={() => composing = false} maxlength="16384" required rows="3" placeholder="Write something worth sharing…"></textarea>
            {#if selected.kind === 'channel' && !editing}<details><summary>Mention people</summary><fieldset><legend>People in this page of messages</legend>{#each Object.values(profiles).filter(p => p.principal_id !== settings?.profile.principal_id && p.kind !== 'system') as person}<label class="mention-choice"><input disabled={busy} type="checkbox" checked={mentions.split(',').includes(person.principal_id)} onchange={event => { const ids = new Set(mentions.split(',').filter(Boolean)); if (event.currentTarget.checked) ids.add(person.principal_id); else ids.delete(person.principal_id); mentions = [...ids].join(','); }} />{person.display_name} ({person.kind})</label>{/each}</fieldset><p class="muted">Recipients must still belong to the channel. Plain text names are not mentions.</p></details>{/if}
            <div class="compose-footer"><span class="muted">Ctrl+Enter to submit. Drafts last only until disconnect or app exit.</span><button type="button" disabled={busy || waiting} onclick={() => confirmation('discard')}>{editing ? 'Discard edit' : 'Discard draft'}</button><button class="primary" disabled={busy || !draft.trim() || editUnknown || (!editing && (!!retrySend || !!retryTopic || !!topic?.closed)) || waiting}>{busy ? 'Saving…' : editing ? 'Save edit' : 'Send message'}</button></div>
          </form>
        {:else}<div class="welcome"><p class="eyebrow">MAKE ROOM FOR CONVERSATION</p><h1>{tab === 'chat' ? 'Keep the conversation going.' : 'Give ideas a place to grow.'}</h1><p>{tab === 'chat' ? 'Choose a channel to catch up or start something new.' : 'Choose a space to browse discussions and open a topic.'}</p></div>{/if}
      </main>
    </div>
  {/if}
</div>
