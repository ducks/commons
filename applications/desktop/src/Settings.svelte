<script lang="ts">
import { untrack } from 'svelte';
import type { Settings } from './types';
import { avatars } from './content';
let { settings, busy, saveProfile, savePreferences, reload }:
 { settings: Settings; busy: boolean; saveProfile: (revision: number, name: string, avatar: string) => Promise<Settings | undefined>;
 savePreferences: (revision: number, timezone: string, theme: string, level: string) => Promise<Settings | undefined>; reload: () => void } = $props();
// Forms hold their original revision until saved or explicitly reloaded.
const initial = untrack(() => settings);
let revision = $state(initial.revision);
let name = $state(initial.profile.display_name);
let avatar = $state(initial.profile.avatar);
let timezone = $state(initial.timezone);
let theme = $state(initial.theme);
let level = $state(initial.notification_level);
async function profile() { const result = await saveProfile(revision, name, avatar); if (result) revision = result.revision; }
async function preferences() { const result = await savePreferences(revision, timezone, theme, level); if (result) revision = result.revision; }
</script>
<section class="settings-panel">
  <div class="section-title"><div><p class="eyebrow">YOUR COMMONS</p><h1>Settings</h1></div><button onclick={reload} disabled={busy}>Reload saved settings</button></div>
  <p class="muted">Your profile is shared with people in your conversations. Preferences are private.</p>
  <form onsubmit={event => { event.preventDefault(); profile(); }}>
    <h2>Profile</h2><label>Display name<input disabled={busy} bind:value={name} required maxlength="80" /></label>
    <label>Avatar<select disabled={busy} bind:value={avatar}>{#each Object.entries(avatars) as [value, symbol]}<option {value}>{symbol} {value}</option>{/each}</select></label>
    <p class="muted">Account type: {settings.profile.kind}. Display names do not change identity or permissions.</p>
    <button class="primary" disabled={busy}>Save profile</button>
  </form>
  <form onsubmit={event => { event.preventDefault(); preferences(); }}>
    <h2>Preferences</h2><label>Timezone<input disabled={busy} bind:value={timezone} required placeholder="America/New_York" /></label>
    <label>Appearance<select disabled={busy} bind:value={theme}><option value="system">Follow system</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
    <label>Notifications<select disabled={busy} bind:value={level}><option value="all">All unread messages</option><option value="mentions">Explicit mentions only</option><option value="none">None</option></select></label>
    <p class="muted">Controls attention badges and in-app notices. Mute overrides this per conversation. Forum replies do not implicitly mention you.</p>
    <button class="primary" disabled={busy}>Save preferences</button>
  </form>
</section>
