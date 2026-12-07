<script lang="ts">
import { onMount } from 'svelte';
import Workspace from './Workspace.svelte';
import { scopedClient, manage, type ConnectionInfo, type Discovery } from './api';
import type { Settings, Failure } from './types';
import './style.css';
let connections = $state<ConnectionInfo[]>([]), selected = $state('');
let ready = $state(false), local = $state(false);
let invitationText = $state(''), pasted = $state(false), uncertain = $state(false);
let profileId = $state(''), profileName = $state('');
let open = $state(false), busy = $state(false), error = $state(''), warning = $state('');
let address = $state(''), invite = $state(''), device = $state('Desktop'), remember = $state(true);
let discovery = $state<Discovery>(), acceptedAddress = $state('');
let statuses = $state<Record<string, { online: boolean; activity: boolean }>>({});
const clients = new Map<string, ReturnType<typeof scopedClient>>();
function client(id: string) { let value = clients.get(id); if (!value) { value = scopedClient(id); clients.set(id, value); } return value; }
function report(cause: unknown) { error = (cause as Failure).message || 'Could not update community connections.'; }
async function startup() {
  try {
    const [records, previous, usable] = await Promise.all([
      manage<ConnectionInfo[]>('list'), manage<string>('selection').catch(cause => { report(cause); return ''; }),
      client('local').request('settings').then(() => true, () => false),
    ]);
    connections = records; local = usable;
    selected = previous === 'local' && local ? 'local' : records.find(c => c.id === previous && !c.removing)?.id || records.find(c => !c.removing)?.id || (local ? 'local' : '');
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
    select(result.connection.id); open = false; discovery = undefined; profileId = result.connection.id; profileName = '';
  } catch (cause) { report(cause); uncertain = ['EnrollmentUncertain', 'InvalidResponse'].includes((cause as Failure).code); }
  finally { busy = false; }
}
async function save(id: string) {
  busy = true; error = ''; warning = '';
  try { await manage('save', { id }); await load(); } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function remove(id: string) {
  busy = true; error = ''; warning = '';
  // Destroy this workspace immediately, including any private drafts and pending results.
  connections = connections.map(c => c.id === id ? { ...c, removing: true } : c);
  if (selected === id) select(connections.find(c => c.id !== id && !c.removing)?.id || (local ? 'local' : ''));
  clients.delete(id); delete statuses[id];
  try { const result = await manage<{ warning: string }>('remove', { id }); warning = result.warning; }
  catch (cause) { report(cause); }
  finally { try { await load(); } catch (cause) { report(cause); } busy = false; }
}
function status(id: string, online: boolean, notice: string) {
  statuses[id] = { online, activity: selected !== id && !!notice };
}
function select(id: string) { selected = id; open = false; profileId = ''; if (statuses[id]) statuses[id].activity = false; manage('selection', { id }).catch(report); }
onMount(() => { startup(); });
</script>
<div class="community-shell" data-ready={ready}>
  <nav class="communities" aria-label="Communities">
    {#if local}<button aria-current={selected === 'local' ? 'page' : undefined} onclick={() => select('local')}>This computer</button>{/if}
    {#each connections as connection (connection.id)}
      <button disabled={connection.removing} aria-current={selected === connection.id ? 'page' : undefined} onclick={() => select(connection.id)}>
        {connection.origin.replace('https://', '')}
        <small>{connection.removing ? 'Removal pending' : statuses[connection.id]?.online ? 'Connected' : 'Disconnected'}{statuses[connection.id]?.activity ? ' · New activity' : ''}</small>
      </button>
    {/each}
    <button disabled={!ready || busy} onclick={() => { open = !open; invite = ''; invitationText = ''; discovery = undefined; error = ''; profileId = ''; }}>Add community</button>
  </nav>
  {#if error}<div class="banner error" role="alert">{error}</div>{/if}
  {#if warning}<div class="banner" role="status">{warning}</div>{/if}
  {#if !ready}<section class="connection-panel" role="status"><h1>Opening Commons</h1><p>Checking your communities and this computer…</p></section>
  {:else if !selected && !open}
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
  {#each connections.filter(c => c.id === selected || c.removing) as connection (connection.id)}
    <div class="connection-tools">
      <span>{connection.storage_pending ? 'Saving session incomplete' : connection.remembered ? 'Saved in Linux keyring' : 'Session-only'} · {connection.principal_id.slice(0, 8)}</span>
      <button disabled={busy || connection.removing} onclick={() => save(connection.id)}>Save session</button>
      <button disabled={busy} onclick={() => remove(connection.id)}>{connection.removing ? 'Retry removal' : 'Remove community'}</button>
    </div>
  {/each}
  {#if profileId}
    <section class="connection-panel" aria-label="Welcome profile"><h1>You’re in</h1><p>Choose the name people will see in this community. You can change it in Settings later.</p>
      <form onsubmit={event => { event.preventDefault(); saveName(); }}>
        <label>Display name<input bind:value={profileName} disabled={busy} required maxlength="80" /></label>
        <button disabled={busy}>Save name and continue</button>
      </form>
      <button disabled={busy} onclick={() => { profileId = ''; error = ''; }}>Skip for now</button>
    </section>
  {/if}
  {#if ready && local}<div hidden={selected !== 'local' || open || !!profileId}><Workspace client={client('local')} active={selected === 'local' && !open} onstatus={(online, notice) => status('local', online, notice)} /></div>{/if}
  {#each connections.filter(c => !c.removing) as connection (connection.id)}
    <div hidden={selected !== connection.id || open || !!profileId}><Workspace scope={connection.id} client={client(connection.id)} remote active={selected === connection.id && !open && !profileId} onstatus={(online, notice) => status(connection.id, online, notice)} /></div>
  {/each}
</div>
