<script lang="ts">
import { onMount, tick } from 'svelte';
import Workspace from './Workspace.svelte';
import { scopedClient, manage, type ConnectionInfo, type Discovery } from './api';
import type { Settings, Failure } from './types';
import './style.css';
let connections = $state<ConnectionInfo[]>([]), selected = $state('');
let ready = $state(false), local = $state(false);
let invitationText = $state(''), pasted = $state(false), uncertain = $state(false);
let switching = $state(false), removingId = $state('');
let connectionSettings = $state(false), label = $state('');
let pairingText = $state(''), pairingConfirm = $state(false), discardPairingConfirm = $state(false);
let themes = $state<Record<string, string>>({}), identities = $state<Record<string, string>>({});
const workspaces: Record<string, { activate: () => Promise<void> } | undefined> = {};
let selectionEpoch = 0;
let profileId = $state(''), profileName = $state('');
let open = $state(false), busy = $state(false), error = $state(''), warning = $state(''), recoveryNotice = $state('');
let address = $state(''), invite = $state(''), device = $state('Desktop'), remember = $state(true);
let discovery = $state<Discovery>(), acceptedAddress = $state('');
let statuses = $state<Record<string, { online: boolean; activity: boolean }>>({});
const clients = new Map<string, ReturnType<typeof scopedClient>>();
function client(id: string) { let value = clients.get(id); if (!value) { value = scopedClient(id); clients.set(id, value); } return value; }
async function report(cause: unknown) {
  const failure = cause as Failure;
  error = failure.message || 'Could not update community connections.';
  if (failure.code === 'RateLimited') error += ' Retry after ' + new Date(Date.now() + (failure.retry_after_seconds ?? 60) * 1000).toLocaleTimeString() + '.';
  await tick(); document.getElementById('connection-error')?.focus();
}
async function startup() {
  try {
    const [records, previous, usable] = await Promise.all([
      manage<ConnectionInfo[]>('list'), manage<string>('selection').catch(cause => { report(cause); return ''; }),
      client('local').request('settings').then(() => true, () => false),
    ]);
    connections = records; local = usable;
    selected = previous === 'local' && local ? 'local' : records.find(c => c.id === previous && !c.removing)?.id || records.find(c => !c.removing)?.id || (local ? 'local' : '');
  connectionSettings = !!records.find(c => c.id === selected)?.replacement_pending;
  } catch (cause) { report(cause); }
  finally { ready = true; }
}
async function inspectInvitation() {
  busy = true; error = ''; discovery = undefined; invite = ''; pasted = false; uncertain = false;
  try {
    const result = await manage<{ invitation: { origin: string; secret: string }; discovery: Discovery }>('inspect_invitation', { text: invitationText });
    address = acceptedAddress = result.invitation.origin; invite = result.invitation.secret;
    discovery = result.discovery; pasted = true; invitationText = '';
  } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function saveName() {
  busy = true; error = '';
  try {
    const current = await client(profileId).request<Settings>('settings');
    await client(profileId).request('save_profile', { revision: current.revision, name: profileName.trim(), avatar: current.profile.avatar });
    profileId = '';
  } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function load() { connections = await manage<ConnectionInfo[]>('list'); }
async function inspect() {
  busy = true; error = ''; discovery = undefined; invite = ''; pasted = false; uncertain = false;
  try { discovery = await manage<Discovery>('inspect', { address }); acceptedAddress = address; } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function join() {
  if (busy || uncertain || !discovery || address !== acceptedAddress) return;
  busy = true; error = '';
  try {
    const result = await manage<{ connection: ConnectionInfo; warning: string }>('join', {
      address: acceptedAddress, node_id: discovery.node_id, community_id: discovery.community_id,
      invite: invite.trim(), device_label: device.trim(), remember,
    });
    invite = ''; warning = result.warning; connections = [...connections.filter(c => c.id !== result.connection.id), result.connection];
    selected = result.connection.id; manage('selection', { id:selected }).catch(report); open = false; connectionSettings = false; discovery = undefined; profileId = result.connection.id; profileName = '';
  } catch (cause) { report(cause); uncertain = ['EnrollmentUncertain', 'InvalidResponse'].includes((cause as Failure).code); }
  finally { busy = false; }
}
async function save(id: string) {
  busy = true; error = ''; warning = '';
  try { await manage('save', { id }); await load(); } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function recover(id: string, op: 'replace' | 'resume_replacement' | 'discard_replacement' | 'cleanup') {
  if (busy) return;
  busy = true; error = ''; warning = ''; recoveryNotice = ''; pairingConfirm = false; discardPairingConfirm = false;
  const text = pairingText; pairingText = '';
  if (op !== 'cleanup') {
    // Unmount before asking the host to replace credentials, including failed attempts.
    connections = connections.map(c => c.id === id ? { ...c, replacement_pending: true } : c);
    clients.delete(id); delete statuses[id]; delete identities[id]; delete themes[id];
    await tick();
  }
  try {
    const result = await manage<{ warning?: string }>(op, { id, ...(op === 'replace' ? { text, device_label: device.trim() } : {}) });
    warning = result.warning || '';
    recoveryNotice = warning ? '' : (op === 'cleanup' ? 'Previous device session cleanup finished.' : op === 'discard_replacement' ? 'Interrupted pairing cleared.' : 'Device session replaced. You can return to your community.');
  } catch (cause) { report(cause); }
  finally { try { await load(); } catch (cause) { report(cause); } busy = false; await tick(); document.getElementById(error ? 'connection-error' : 'connection-notice')?.focus(); }
}
async function remove(id: string) {
  removingId = ''; busy = true; error = ''; warning = '';
  // Destroy this workspace immediately, including any private drafts and pending results.
  connections = connections.map(c => c.id === id ? { ...c, removing: true } : c);
  if (selected === id) { selected = ''; connectionSettings = false; }
  clients.delete(id); delete statuses[id]; delete identities[id]; delete themes[id];
  try { const result = await manage<{ warning: string }>('remove', { id }); warning = result.warning; }
  catch (cause) { report(cause); }
  finally { try { await load(); } catch (cause) { report(cause); } busy = false; const pending = connections.find(c => c.id === id && c.removing); if (pending) { selected = id; connectionSettings = true; } else if (!selected) await select(connections.find(c => !c.removing)?.id || (local ? 'local' : '')); }
}
function status(id: string, online: boolean, notice: string) {
  statuses[id] = { online, activity: selected !== id && !!notice };
}
async function select(id: string) {
  const epoch = ++selectionEpoch; busy = true; switching = true; error = ''; recoveryNotice = '';
  try {
    await workspaces[id]?.activate();
    if (epoch !== selectionEpoch) return;
    selected = id; open = false; profileId = ''; connectionSettings = connections.some(c => c.id === id && (c.removing || c.replacement_pending));
    pairingText = ''; pairingConfirm = false; discardPairingConfirm = false;
    label = connections.find(c => c.id === id)?.label || '';
    if (statuses[id]) statuses[id].activity = false;
    await manage('selection', { id });
  } catch (cause) { report(cause); }
  finally { if (epoch === selectionEpoch) { busy = false; switching = false; } }
}
async function rename(id: string) {
  busy = true; error = '';
  try { await manage('label', { id, label }); await load(); } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function showConnectionSettings() { connectionSettings = true; open = false; profileId = ''; label = connections.find(c => c.id === selected)?.label || ''; await tick(); document.getElementById('connection-settings-title')?.focus(); }
onMount(() => { startup(); });
</script>
<div class="community-shell" data-ready={ready} data-theme={themes[selected] || 'system'}>
  <nav class="communities" aria-label="Communities">
    {#if local}<button disabled={busy} aria-current={selected === 'local' ? 'page' : undefined} onclick={() => select('local')}>This computer</button>{/if}
    {#each connections as connection (connection.id)}
      <button disabled={busy} title={connection.origin} aria-current={selected === connection.id ? 'page' : undefined} onclick={() => select(connection.id)}>
        {connection.label || connection.origin.replace('https://', '')}
        <small>{connection.removing ? 'Removal pending' : connection.replacement_pending ? 'Pairing incomplete' : statuses[connection.id]?.online ? 'Connected' : 'Disconnected'}{statuses[connection.id]?.activity ? ' · New activity' : ''}</small>
      </button>
    {/each}
    <button disabled={!ready || busy} onclick={() => { if (open) { select(selected); return; } open = true; connectionSettings = false; invite = ''; invitationText = ''; discovery = undefined; error = ''; profileId = ''; }}>Add community</button>
    {#if connections.some(c => c.id === selected)}<button disabled={busy} onclick={showConnectionSettings}>Community settings</button>{/if}
  </nav>
  {#if switching}<div class="banner" role="status">Opening community…</div>{/if}
  {#if error}<div class="banner error" id="connection-error" tabindex="-1" role="alert">{error}</div>{/if}
  {#if warning || (recoveryNotice && connectionSettings && !open)}<div class="banner" id="connection-notice" tabindex="-1" role="status">{warning || recoveryNotice}</div>{/if}
  {#if !ready}<section class="connection-panel" role="status"><h1>Opening Commons</h1><p>Checking your communities and this computer…</p></section>
  {:else if !selected && !open && !connectionSettings && !switching}
    <section class="connection-panel"><p class="eyebrow">COMMONS</p><h1>Welcome to Commons</h1>
      <p>Chat and discussions with your communities. Have an invitation? Join to get started.</p>
      <button class="primary" onclick={() => { open = true; }}>Join a community</button>
      <p>You can join a community hosted elsewhere. Hosting on this computer is optional.</p>
    </section>
  {/if}
  {#if open}
    <section class="connection-panel" aria-label="Add community">
      {#if !discovery}
      <h1>Join a community</h1><p>Paste the private invitation your administrator shared with you. Keep it private until you join.</p>
      <form onsubmit={event => { event.preventDefault(); inspectInvitation(); }}>
        <label>Private invitation<textarea bind:value={invitationText} disabled={busy} required maxlength="4096" autocomplete="off" spellcheck="false" oninput={() => { discovery = undefined; invite = ''; pasted = false; }}></textarea></label>
        <button disabled={busy}>Review invitation</button>
      </form>
      <p>Or enter a community address and invitation code manually.</p>
      <form onsubmit={event => { event.preventDefault(); inspect(); }}>
        <label>Community address<input type="url" bind:value={address} disabled={busy} placeholder="https://community.example.org" required oninput={() => { discovery = undefined; invite = ''; }} /></label>
        <button disabled={busy}>Inspect community</button>
      </form>
      {/if}
      {#if discovery && acceptedAddress === address}
        <h1>Review your invitation</h1>
        <button disabled={busy} onclick={() => { discovery = undefined; invite = ''; pasted = false; error = ''; }}>Change invitation or address</button>
        <p>You are joining <strong>{acceptedAddress}</strong>.</p><details><summary>Connection identity</summary><dl><dt>Node</dt><dd>{discovery.node_id}</dd><dt>Community</dt><dd>{discovery.community_id}</dd><dt>Available</dt><dd>{discovery.capabilities.join(', ')}</dd></dl></details>
        <form onsubmit={event => { event.preventDefault(); join(); }}>
          {#if !pasted}<label>Invitation secret<input type="password" bind:value={invite} disabled={busy} required autocomplete="off" maxlength="256" /></label>{/if}
          <label>Device name<input bind:value={device} disabled={busy} required maxlength="100" /></label>
          <label class="remember"><input type="checkbox" bind:checked={remember} disabled={busy} />Remember this device</label>
          <p>{remember ? 'Your Linux keyring keeps your session private. Unlock it before joining.' : 'Session-only: closing Commons forgets this credential. A new pairing invitation will be needed next time.'}</p>
          <button class="primary" disabled={busy || uncertain}>Accept identity and join</button>
        </form>
      {/if}
    </section>
  {/if}
  {#if connectionSettings}
    {#each connections.filter(c => c.id === selected) as connection (connection.id)}
      <section class="connection-panel" aria-label="Community settings">
        <h1 id="connection-settings-title" tabindex="-1">Community settings</h1><p>Connection settings for this device. Your profile and preferences live in the community’s Settings.</p><p>{connection.origin}</p>
        {#if identities[connection.id]}<p>Signed in as <strong>{identities[connection.id]}</strong></p>{/if}
        <p>{connection.storage_pending ? 'Saving session incomplete' : connection.remembered ? 'Saved in Linux keyring' : 'Session-only'}</p>
        <form onsubmit={event => { event.preventDefault(); rename(connection.id); }}>
          <label>Local community label<input bind:value={label} maxlength="80" disabled={busy || connection.removing} placeholder="Use the hostname" /></label>
          <p>This name is only for this device. It does not change the community’s identity.</p>
          <button disabled={busy || connection.removing}>Save label</button>
        </form>
        {#if !connection.removing}
          <section aria-label="Account recovery"><h2>Recover this account</h2>
            <p>Ask the administrator for a pairing invitation for account <code>{connection.principal_id}</code>. An invitation for a new account cannot replace this session.</p>
            {#if connection.cleanup_slot}
              <p>The replacement is active. Previous-session cleanup is incomplete.</p><button disabled={busy} onclick={() => recover(connection.id, 'cleanup')}>Finish cleanup</button>
            {:else}
              {#if connection.replacement_pending}
                <p role="status">Pairing is incomplete. This workspace is paused. Ask the administrator to check the attempted invitation before issuing another one.</p>
                {#if connection.replacement_slot}<button disabled={busy} onclick={() => recover(connection.id, 'resume_replacement')}>Resume saved pairing</button>{/if}
                <button disabled={busy} onclick={() => discardPairingConfirm = true}>Clear interrupted pairing</button>
                {#if discardPairingConfirm}<div role="alert"><p>Clear the staged credential? Any session whose credential was lost needs administrator revocation. Your workspace will remain paused until a new pairing succeeds.</p><button disabled={busy} onclick={() => recover(connection.id, 'discard_replacement')}>Confirm clear pairing</button><button disabled={busy} onclick={() => discardPairingConfirm = false}>Keep pairing</button></div>{/if}
              {/if}
              {#if !connection.replacement_slot}
                <form onsubmit={event => { event.preventDefault(); pairingConfirm = true; }}>
                  <label>Pairing invitation<textarea bind:value={pairingText} disabled={busy} required maxlength="4096" autocomplete="off" spellcheck="false"></textarea></label>
                  <label>Replacement device name<input bind:value={device} disabled={busy} required maxlength="100" /></label>
                  <p>{connection.remembered || connection.storage_pending ? 'The replacement will be saved in your Linux keyring.' : 'Session-only: the replacement will be forgotten when Commons closes.'}</p>
                  <button disabled={busy}>Replace device session</button>
                </form>
                {#if pairingConfirm}<div role="alert"><p>Replace this device session and discard this community’s unsent drafts? Pending sends may already be saved. The saved community and account must match.</p><button disabled={busy} onclick={() => recover(connection.id, 'replace')}>Confirm replacement</button><button disabled={busy} onclick={() => pairingConfirm = false}>Keep current session</button></div>{/if}
              {/if}
            {/if}
          </section>
        {/if}
        {#if removingId === connection.id}<div role="alert"><p>Remove this community and discard all its unsent drafts? This cannot be undone. Pending messages may already be saved on the server; removal does not cancel them.</p><button disabled={busy} onclick={() => remove(connection.id)}>Confirm removal</button><button disabled={busy} onclick={() => removingId = ''}>Keep community</button></div>{/if}
        <details><summary>Connection identity</summary><dl><dt>Node</dt><dd>{connection.node_id}</dd><dt>Community</dt><dd>{connection.community_id}</dd><dt>Account</dt><dd>{connection.principal_id}</dd></dl></details>
        <div class="toolbar"><button disabled={busy || connection.removing || connection.replacement_pending} onclick={() => save(connection.id)}>Save session</button>
        <button disabled={busy} onclick={() => { if (connection.removing) remove(connection.id); else removingId = connection.id; }}>{connection.removing ? 'Retry removal' : 'Remove community'}</button>
        <button disabled={busy || connection.removing || connection.replacement_pending} onclick={() => select(selected)}>Back to community</button></div>
      </section>
    {/each}
  {/if}
  {#if profileId}
    <section class="connection-panel" aria-label="Welcome profile"><h1>You’re in</h1><p>Choose the name people will see in this community. You can change it in Settings later.</p>
      <form onsubmit={event => { event.preventDefault(); saveName(); }}>
        <label>Display name<input bind:value={profileName} disabled={busy} required maxlength="80" /></label>
        <button disabled={busy}>Save name and continue</button>
      </form>
      <button disabled={busy} onclick={() => { profileId = ''; error = ''; }}>Skip for now</button>
    </section>
  {/if}
  {#if ready && local}<div hidden={selected !== 'local' || open || !!profileId || connectionSettings || switching}><Workspace bind:this={workspaces['local']} ontheme={theme => themes['local'] = theme} onidentity={name => identities['local'] = name} client={client('local')} active={selected === 'local' && !open && !connectionSettings && !profileId && !switching} onstatus={(online, notice) => status('local', online, notice)} /></div>{/if}
  {#each connections.filter(c => !c.removing && !c.replacement_pending) as connection (connection.id)}
    <div hidden={selected !== connection.id || open || !!profileId || connectionSettings || switching}><Workspace bind:this={workspaces[connection.id]} ontheme={theme => themes[connection.id] = theme} onidentity={name => identities[connection.id] = name} scope={connection.id} client={client(connection.id)} onrecover={showConnectionSettings} remote active={selected === connection.id && !open && !profileId && !connectionSettings && !switching} onstatus={(online, notice) => status(connection.id, online, notice)} /></div>
  {/each}
</div>
