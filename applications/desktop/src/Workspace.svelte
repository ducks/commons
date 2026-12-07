<script lang="ts">
import { onMount, tick } from 'svelte';
import { request as localRequest, page as localPage } from './api';
let { scope = 'local', client = { request: localRequest, page: localPage }, active = true, remote = false, onstatus = (_connected: boolean, _notice: string) => {} }: { scope?: string; client?: { request: typeof localRequest; page: typeof localPage }; active?: boolean; remote?: boolean; onstatus?: (connected: boolean, notice: string) => void } = $props();
const composerId = $derived('composer-' + scope);
const headingId = $derived('heading-' + scope);
async function request<T>(op: string, fields: Record<string, unknown> = {}): Promise<T> {
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  const result = await client.request<T>(op, fields);
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  return result;
}
async function page<T>(op: string, fields: Record<string, unknown> = {}, cursor = '') {
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  const result = await client.page<T>(op, fields, cursor);
  if (stopped) throw { code: 'Cancelled', message: 'Workspace closed.' };
  return result;
}
import { content } from './content';
import Message from './Message.svelte';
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
let messageCursor = $state(''), nextMessage = $state(''), previousMessages = $state<string[]>([]);
let draft = $state(''), mentions = $state(''), reply = $state(''), editing = $state<Envelope>();
let title = $state(''), opening = $state(''), createOpen = $state(false), settingsKey = $state(0);
let chatPage = '', spacePage = '', topicPage = '';
let cursor = '', generation = 0, stopped = false, refreshing = false, retryAt = 0;
let retrySend = $state<{ id: string; key: string; text: string; reply: string; chat: boolean; mentions: string[] }>();
let retryTopic = $state<{ space: string; title: string; text: string; key: string }>();
const seen = new Set<string>();
function clearView() {
  selected = undefined; topic = undefined; messages = []; profiles = {}; mute = undefined; activity = []; activityUnavailable = false;
  draft = ''; mentions = ''; reply = ''; editing = undefined; messageCursor = ''; nextMessage = ''; previousMessages = [];
}
function clearPrivate() {
  generation++; clearView(); chats = []; spaces = []; topics = []; attention = {}; space = undefined;
  chatPage = ''; spacePage = ''; topicPage = '';
  settings = undefined; createOpen = false; title = ''; opening = ''; notice = ''; seen.clear();
}
function failed(cause: unknown) {
  const failure = cause as Failure;
  if (stopped || failure.code === 'Cancelled') return;
  if (failure.code === 'RateLimited') { retryAt = Date.now() + 60000; error = 'Community request limit reached. Background sync will retry in one minute.'; return; }
  if (['AccessDenied', 'Unauthenticated', 'IdentityMismatch', 'ProtocolMismatch', 'CredentialStorage'].includes(failure.code)) {
    clearPrivate(); retrySend = undefined; retryTopic = undefined; connected = false; cursor = '';
    error = failure.code === 'AccessDenied' ? 'Access changed. Private views were cleared. Reconnect to load what you can access.' : failure.message;
  } else if (!failure.code || failure.code === 'Unavailable') {
    clearPrivate(); connected = false; cursor = '';
    error = 'Disconnected. Private views were cleared. Reconnect when the service is available.';
  } else if (failure.code === 'Conflict') {
    error = 'This changed in another client. Reload the saved version before editing again.';
  } else if (failure.code === 'TopicClosed') {
    error = 'This topic is closed. Your reply was not sent.';
  } else error = failure.message || String(cause);
}
async function action<T>(work: () => Promise<T>): Promise<T | undefined> {
  if (busy) return;
  busy = true; error = ''; notice = '';
  while (refreshing) await new Promise(resolve => setTimeout(resolve, 20));
  try { return await work(); } catch (cause) { failed(cause); } finally { busy = false; }
}
async function loadLists() {
  const c = await page<Chat>('chats', {}, chatPage); const s = await page<Space>('spaces', {}, spacePage);
  const counts: Record<string, Attention> = {};
  for (const item of c.items) counts[item.channel.id] = await request('notifications', { id: item.channel.id });
  chats = c.items; chatCursor = c.next_cursor; spaces = s.items; spaceCursor = s.next_cursor; attention = counts;
}
async function connect() {
  await action(async () => {
    clearPrivate(); cursor = await request<string>('begin');
    settings = await request<Settings>('settings'); await loadLists(); connected = true; settingsKey++;
  });
}
async function loadMessages() {
  if (!selected) return;
  const id = selected.id, epoch = generation;
  const result = await page<Envelope>('messages', { id }, messageCursor);
  const authors: Record<string, Profile> = {};
  for (const author of new Set(result.items.map(m => m.base.author_id))) authors[author] = await request('profile', { id: author });
  const preferences = await request<Mute>('conversation_preferences', { id });
  if (epoch !== generation || selected?.id !== id) return;
  messages = result.items; nextMessage = result.next_cursor; profiles = authors; mute = preferences;
}
async function selectConversation(value: Conversation) {
  await action(async () => {
    generation++; clearView(); selected = await request<Conversation>('conversation', { id: value.id });
    if (selected.kind === 'topic') topic = await request<Topic>('topic', { id: selected.id });
    await loadMessages(); await tick(); document.getElementById(headingId)?.focus();
  });
}
async function selectSpace(value: Space) {
  await action(async () => {
    generation++; clearView(); space = value; topicPage = ''; const result = await page<Topic>('topics', { space: value.id });
    topics = result.items; topicCursor = result.next_cursor;
  });
}
async function switchTab(value: typeof tab) {
  await action(async () => {
    generation++; clearView(); tab = value; createOpen = false;
    if (value === 'settings') settingsKey++;
  });
}
async function navigateMessages(next: boolean) {
  await action(async () => {
    if (next) { previousMessages = [...previousMessages, messageCursor]; messageCursor = nextMessage; }
    else { messageCursor = previousMessages.at(-1) || ''; previousMessages = previousMessages.slice(0, -1); }
    await loadMessages();
  });
}
async function send() {
  if (!selected || !draft.trim()) return;
  await action(async () => {
    if (editing) {
      await request('edit', { id: editing.base.id, revision: editing.base.revision, text: draft });
    } else {
      const fields = { id: selected!.id, text: draft, reply, chat: selected!.kind === 'channel', mentions: mentions.split(/[\s,]+/).filter(Boolean) };
      if (!retrySend || JSON.stringify({ ...retrySend, key: '' }) !== JSON.stringify({ ...fields, key: '' })) retrySend = { ...fields, key: crypto.randomUUID() };
      await request('send', retrySend); retrySend = undefined;
    }
    draft = ''; mentions = ''; reply = ''; editing = undefined; await loadMessages(); notice = 'Message saved.';
  });
}
async function retryPending() {
  await action(async () => {
    if (retrySend) { await request('conversation', { id: retrySend.id }); await request('send', retrySend); retrySend = undefined; }
    if (retryTopic) { await request('open_topic', retryTopic); retryTopic = undefined; }
    notice = 'Pending action confirmed. Open the conversation to view it.';
  });
}
async function openTopic() {
  if (!space) return;
  await action(async () => {
    const fields = { space: space!.id, title, text: opening };
    if (!retryTopic || retryTopic.space !== fields.space || retryTopic.title !== title || retryTopic.text !== opening) retryTopic = { ...fields, key: crypto.randomUUID() };
    const result = await request<{ topic: Topic }>('open_topic', retryTopic); retryTopic = undefined;
    title = ''; opening = ''; createOpen = false; selected = result.topic.conversation; topic = result.topic;
    const list = await page<Topic>('topics', { space: space!.id }); topics = list.items; topicCursor = list.next_cursor;
    await loadMessages();
  });
}
function composeReply(message: Envelope) { if (busy) return; reply = message.base.id; editing = undefined; document.getElementById(composerId)?.focus(); }
function editMessage(message: Envelope) { if (busy) return; editing = message; draft = content(message).text; reply = ''; document.getElementById(composerId)?.focus(); }
async function hideMessage(message: Envelope) { await action(async () => { await request('hide', { id: message.base.id, revision: message.base.revision }); await loadMessages(); }); }
async function saveProfile(revision: number, name: string, avatar: string) {
  return action(async () => { const saved = await request<Settings>('save_profile', { revision, name, avatar }); settings = saved; notice = 'Profile saved.'; return saved; });
}
async function savePreferences(revision: number, timezone: string, theme: string, level: string) {
  return action(async () => { const saved = await request<Settings>('save_preferences', { revision, timezone, theme, level }); settings = saved; notice = 'Preferences saved.'; await loadLists(); return saved; });
}
async function poll() {
  if (!connected || busy || refreshing || stopped || Date.now() < retryAt) return;
  refreshing = true;
  try {
    // Serialize bounded catch-up batches. Never queue overlapping polls.
    const changes = await request<Changes>('changes', { cursor });
    cursor = changes.cursor;
    if (changes.items.some(c => c.kind === 'access_lost')) {
      clearPrivate(); retrySend = undefined; retryTopic = undefined; connected = false; cursor = '';
      error = 'Access changed. Private views were cleared. Reconnect to continue.'; return;
    }
    if (changes.items.some(c => c.kind === 'settings_changed')) settings = await request<Settings>('settings');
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
$effect(() => { onstatus(connected, notice); });
let typingAt = 0;
function typing() { typingAt = Date.now(); }
onMount(() => {
  connect(); const interval = setInterval(poll, 1500);
  return () => { stopped = true; generation++; clearInterval(interval); };
});
</script>

<div class="app" data-theme={settings?.theme || 'system'}>
  <header class="topbar"><div class="brand"><span class="mark" aria-hidden="true">c</span><strong>Commons</strong><span class="muted">A place to work together</span></div>
    <span class:online={connected} class="connection" role="status">{connected ? 'Connected' : 'Disconnected'}</span>
  </header>
  <nav class="tabs" aria-label="Applications">
    {#each ['chat', 'forum', 'settings'] as item}<button aria-current={tab === item ? 'page' : undefined} disabled={!connected || busy} onclick={() => switchTab(item as typeof tab)}>{item === 'chat' ? 'Chat' : item === 'forum' ? 'Forum' : 'Settings'}</button>{/each}
    {#if settings}<span class="identity">{settings.profile.display_name} <small>{settings.profile.kind}</small></span>{/if}
  </nav>
  {#if error}<div class="banner error" role="alert">{error}</div>{/if}
  {#if notice}<div class="banner" role="status">{notice}<button aria-label="Dismiss notice" onclick={() => notice = ''}>Dismiss</button></div>{/if}
  {#if !connected}
    <main class="welcome"><p class="eyebrow">{remote ? 'YOUR COMMUNITY' : 'YOUR LOCAL WORKSPACE'}</p><h1>Conversations belong here.</h1><p>{remote ? 'Connect to your community using its saved device session.' : 'Commons connects to the collaboration service using your Linux account.'}</p><button class="primary" disabled={busy} onclick={connect}>{busy ? 'Connecting…' : 'Reconnect'}</button></main>
  {:else if tab === 'settings' && settings}
    <main>{#key settingsKey}<SettingsView {settings} {busy} {saveProfile} {savePreferences} reload={() => action(async () => { settings = await request<Settings>('settings'); settingsKey++; })} />{/key}</main>
  {:else}
    <div class="workspace">
      <aside aria-label={tab === 'chat' ? 'Channels' : 'Forum spaces'}>
        <p class="eyebrow">{tab === 'chat' ? 'CHANNELS' : 'FORUM SPACES'}</p>
        {#if tab === 'chat'}
          {#each chats as chat}<button class="list-item" class:selected={selected?.id === chat.channel.id} disabled={busy} onclick={() => selectConversation(chat.channel)}><span># {chat.channel.title}</span>{#if attention[chat.channel.id]?.attention_count}<span class="count">{attention[chat.channel.id].attention_count}{attention[chat.channel.id].attention_capped ? '+' : ''}</span>{/if}</button>{/each}
          {#if !chats.length}<p class="muted">No channels are available to you yet. Ask an administrator to add you.</p>{/if}
          {#if chatCursor}<button disabled={busy} onclick={() => action(async () => { chatPage = chatCursor; const p = await page<Chat>('chats', {}, chatPage); chats = p.items; chatCursor = p.next_cursor; })}>Next channels</button>{/if}
        {:else}
          {#each spaces as item}<button class="list-item" class:selected={space?.id === item.id} disabled={busy} onclick={() => selectSpace(item)}>{item.title}</button>{/each}
          {#if !spaces.length}<p class="muted">No forum spaces are available to you yet. Ask an administrator to add you.</p>{/if}
          {#if spaceCursor}<button disabled={busy} onclick={() => action(async () => { spacePage = spaceCursor; const p = await page<Space>('spaces', {}, spacePage); spaces = p.items; spaceCursor = p.next_cursor; })}>Next spaces</button>{/if}
        {/if}
        <button class="refresh" disabled={busy} onclick={() => action(async () => { chatPage = ''; spacePage = ''; await loadLists(); if (space) { topicPage = ''; const p = await page<Topic>('topics', { space: space.id }); topics = p.items; topicCursor = p.next_cursor; } })}>Refresh lists</button>
        {#if retrySend || retryTopic}<button disabled={busy} onclick={retryPending}>Retry pending action</button>{/if}
      </aside>
      <main class="conversation">
        {#if tab === 'forum' && space && !selected}
          <div class="section-title"><div><p class="eyebrow">FORUM</p><h1>{space.title}</h1></div><button class="primary" disabled={busy} onclick={() => createOpen = !createOpen}>New topic</button></div>
          {#if createOpen}<form class="new-topic" onsubmit={event => { event.preventDefault(); openTopic(); }}><label>Topic title<input disabled={busy} bind:value={title} required maxlength="200" /></label><label>Opening message<textarea disabled={busy} bind:value={opening} required rows="5"></textarea></label><button class="primary" disabled={busy}>Create topic</button></form>{/if}
          {#each topics as item}<button class="topic-row" disabled={busy} onclick={() => selectConversation(item.conversation)}><strong>{item.conversation.title}</strong><span>{item.closed ? 'Closed' : 'Open'}</span></button>{/each}
          {#if !topics.length}<p class="muted">Start the first discussion in this space.</p>{/if}
          {#if topicCursor}<button disabled={busy} onclick={() => action(async () => { topicPage = topicCursor; const p = await page<Topic>('topics', { space: space!.id }, topicPage); topics = p.items; topicCursor = p.next_cursor; })}>Next topics</button>{/if}
        {:else if selected}
          <div class="section-title"><div><p class="eyebrow">{selected.kind === 'channel' ? 'CHAT' : 'DISCUSSION'}</p><h1 id={headingId} tabindex="-1">{selected.title}</h1></div>
            <div class="toolbar">
              {#if tab === 'forum'}<button disabled={busy} onclick={() => action(async () => { generation++; clearView(); })}>Topics</button>{/if}
              {#if mute}<button disabled={busy} onclick={() => action(async () => { mute = await request<Mute>('mute', { id: selected!.id, revision: mute!.revision, muted: !mute!.muted }); await loadLists(); })}>{mute.muted ? 'Unmute' : 'Mute'}</button>{/if}
              {#if topic && ['owner', 'moderator'].includes(selected.role)}<button disabled={busy} onclick={() => action(async () => { topic = await request<Topic>('close', { id: selected!.id, revision: topic!.revision, closed: !topic!.closed }); await loadMessages(); })}>{topic.closed ? 'Reopen topic' : 'Close topic'}</button>{/if}
            </div>
          </div>
          {#if topic?.closed}<p class="banner">This topic is closed to new replies.</p>{/if}
          <section class="timeline" aria-label="Messages">
            {#each messages as message (message.base.id)}<Message disabled={busy} {message} profile={profiles[message.base.author_id]} timezone={settings?.timezone} own={message.base.author_id === settings?.profile.principal_id} moderator={['owner', 'moderator'].includes(selected.role)} onreply={topic?.closed ? undefined : composeReply} onedit={editMessage} onhide={hideMessage} />{/each}
            {#if !messages.length}<p class="empty">No messages yet. Say hello.</p>{/if}
          </section>
          <div class="pagination"><button disabled={busy || !previousMessages.length} onclick={() => navigateMessages(false)}>Previous messages</button><button disabled={busy || !nextMessage} onclick={() => navigateMessages(true)}>Next messages</button><button disabled={busy || !messages.length} onclick={() => action(async () => { await request('read', { id: selected!.id, position: messages.at(-1)!.base.position }); await loadLists(); notice = 'Read through the displayed messages.'; })}>Mark displayed read</button></div>
          {#if selected.kind === 'channel'}<p class="activity" aria-live="polite">{activityUnavailable ? 'Live activity unavailable' : activity.filter(a => a.principal_id !== settings?.profile.principal_id && a.typing).length ? 'Someone is typing…' : `${activity.length} present`}</p>{/if}
          {#if !topic?.closed || editing}<form class="composer" onsubmit={event => { event.preventDefault(); send(); }}>
            {#if reply || editing}<p>{editing ? 'Editing message' : `Reply to ${reply.slice(0, 8)}`} <button disabled={busy} type="button" onclick={() => { editing = undefined; reply = ''; draft = ''; }}>Cancel</button></p>{/if}
            <label for={composerId}>{editing ? 'Edit message' : 'Message'}</label><textarea disabled={busy} id={composerId} bind:value={draft} oninput={typing} required rows="3" placeholder="Write something worth sharing…"></textarea>
            {#if selected.kind === 'channel' && !editing}<details><summary>Mention people</summary><fieldset><legend>People in this page of messages</legend>{#each Object.values(profiles).filter(p => p.principal_id !== settings?.profile.principal_id && p.kind !== 'system') as person}<label class="mention-choice"><input disabled={busy} type="checkbox" checked={mentions.split(',').includes(person.principal_id)} onchange={event => { const ids = new Set(mentions.split(',').filter(Boolean)); if (event.currentTarget.checked) ids.add(person.principal_id); else ids.delete(person.principal_id); mentions = [...ids].join(','); }} />{person.display_name} ({person.kind})</label>{/each}</fieldset><p class="muted">Recipients must still belong to the channel. Plain text names are not mentions.</p></details>{/if}
            <div class="compose-footer"><span class="muted">Plain text. Content is never executed.</span><button class="primary" disabled={busy || !draft.trim()}>{busy ? 'Saving…' : editing ? 'Save edit' : 'Send message'}</button></div>
          </form>{/if}
        {:else}<div class="welcome"><p class="eyebrow">MAKE ROOM FOR CONVERSATION</p><h1>{tab === 'chat' ? 'Keep the conversation going.' : 'Give ideas a place to grow.'}</h1><p>{tab === 'chat' ? 'Choose a channel to catch up or start something new.' : 'Choose a space to browse discussions and open a topic.'}</p></div>{/if}
      </main>
    </div>
  {/if}
</div>
