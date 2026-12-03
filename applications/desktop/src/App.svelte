<script lang="ts">
import { onMount } from 'svelte';
import Workspace from './Workspace.svelte';
import { scopedClient, manage, type ConnectionInfo, type Discovery } from './api';
import type { Failure } from './types';
import './style.css';
let connections = $state<ConnectionInfo[]>([]), selected = $state('local');
let open = $state(false), busy = $state(false), error = $state(''), warning = $state('');
let address = $state(''), invite = $state(''), device = $state('Desktop'), remember = $state(true);
let discovery = $state<Discovery>(), acceptedAddress = $state('');
let statuses = $state<Record<string, { online: boolean; activity: boolean }>>({});
const clients = new Map<string, ReturnType<typeof scopedClient>>();
function client(id: string) { let value = clients.get(id); if (!value) { value = scopedClient(id); clients.set(id, value); } return value; }
function report(cause: unknown) { error = (cause as Failure).message || 'Could not update community connections.'; }
async function load() { connections = await manage<ConnectionInfo[]>('list'); }
async function inspect() {
  busy = true; error = ''; discovery = undefined; invite = '';
  try { discovery = await manage<Discovery>('inspect', { address }); acceptedAddress = address; } catch (cause) { report(cause); }
  finally { busy = false; }
}
async function join() {
  if (!discovery || address !== acceptedAddress) return;
  busy = true; error = '';
  try {
    const result = await manage<{ connection: ConnectionInfo; warning: string }>('join', {
      address: acceptedAddress, node_id: discovery.node_id, community_id: discovery.community_id,
      invite: invite.trim(), device_label: device.trim(), remember,
    });
    invite = ''; warning = result.warning; await load(); selected = result.connection.id; open = false; discovery = undefined;
  } catch (cause) { report(cause); }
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
  if (selected === id) selected = 'local';
  clients.delete(id); delete statuses[id];
  try { const result = await manage<{ warning: string }>('remove', { id }); warning = result.warning; }
  catch (cause) { report(cause); }
  finally { try { await load(); } catch (cause) { report(cause); } busy = false; }
}
function status(id: string, online: boolean, notice: string) {
  statuses[id] = { online, activity: selected !== id && !!notice };
}
function select(id: string) { selected = id; if (statuses[id]) statuses[id].activity = false; }
onMount(() => { load().catch(report); });
</script>
<div class="community-shell">
  <nav class="communities" aria-label="Communities">
    <button aria-current={selected === 'local' ? 'page' : undefined} onclick={() => select('local')}>This computer</button>
    {#each connections as connection (connection.id)}
      <button disabled={connection.removing} aria-current={selected === connection.id ? 'page' : undefined} onclick={() => select(connection.id)}>
        {connection.origin.replace('https://', '')}
        <small>{connection.removing ? 'Removal pending' : statuses[connection.id]?.online ? 'Connected' : 'Disconnected'}{statuses[connection.id]?.activity ? ' · New activity' : ''}</small>
      </button>
    {/each}
    <button onclick={() => { open = !open; invite = ''; discovery = undefined; error = ''; }}>Add community</button>
  </nav>
  {#if error}<div class="banner error" role="alert">{error}</div>{/if}
  {#if warning}<div class="banner" role="status">{warning}</div>{/if}
  {#if open}
    <section class="connection-panel" aria-label="Add community">
      <h1>Add a community</h1><p>Inspect its HTTPS address, then accept its identity and redeem your invitation.</p>
      <form onsubmit={event => { event.preventDefault(); inspect(); }}>
        <label>Community address<input type="url" bind:value={address} disabled={busy} placeholder="https://community.example.org" required oninput={() => { discovery = undefined; invite = ''; }} /></label>
        <button disabled={busy}>Inspect community</button>
      </form>
      {#if discovery && acceptedAddress === address}
        <dl><dt>Node</dt><dd>{discovery.node_id}</dd><dt>Community</dt><dd>{discovery.community_id}</dd><dt>Available</dt><dd>{discovery.capabilities.join(', ')}</dd></dl>
        <form onsubmit={event => { event.preventDefault(); join(); }}>
          <label>Invitation secret<input type="password" bind:value={invite} disabled={busy} required autocomplete="off" /></label>
          <label>Device name<input bind:value={device} disabled={busy} required maxlength="100" /></label>
          <label class="remember"><input type="checkbox" bind:checked={remember} disabled={busy} />Save session in Linux keyring</label>
          <p>{remember ? 'Unlock your keyring before joining. Sessions never go into ordinary configuration files.' : 'Session-only: closing Commons forgets this credential. A new pairing invitation will be needed next time.'}</p>
          <button class="primary" disabled={busy}>Accept identity and join</button>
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
  <div hidden={selected !== 'local' || open}><Workspace client={client('local')} active={selected === 'local' && !open} onstatus={(online, notice) => status('local', online, notice)} /></div>
  {#each connections.filter(c => !c.removing) as connection (connection.id)}
    <div hidden={selected !== connection.id || open}><Workspace scope={connection.id} client={client(connection.id)} remote active={selected === connection.id && !open} onstatus={(online, notice) => status(connection.id, online, notice)} /></div>
  {/each}
</div>
