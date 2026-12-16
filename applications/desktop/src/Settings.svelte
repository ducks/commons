<script lang="ts">
import { untrack, tick } from 'svelte';
import type { Settings, Failure } from './types';
import { avatars } from './content';
let { settings, busy, saveProfile, savePreferences, reload, searchTimezones, active = true, headingId = 'settings-title' }:
 { settings: Settings; busy: boolean; saveProfile: (revision: number, name: string, avatar: string) => Promise<Settings | undefined>;
 savePreferences: (revision: number, timezone: string, theme: string, level: string) => Promise<Settings | undefined>; reload: () => void;
 searchTimezones: (search: string) => Promise<string[]>; headingId?: string; active?: boolean } = $props();
// Forms retain their loaded revision until saved or explicitly reloaded.
const initial = untrack(() => settings);
let revision = $state(initial.revision);
let name = $state(initial.profile.display_name), avatar = $state(initial.profile.avatar);
let timezone = $state(initial.timezone), theme = $state(initial.theme), level = $state(initial.notification_level);
let profileStatus = $state(''), preferencesStatus = $state(''), searchStatus = $state('');
let query = $state(''), matches = $state<string[]>([]), searching = $state(false), reloadOpen = $state(false);
let profileFeedback = $state<HTMLParagraphElement>(), preferencesFeedback = $state<HTMLParagraphElement>(), reloadPrompt = $state<HTMLDivElement>(), reloadButton = $state<HTMLButtonElement>();
function revealFeedback(element?: HTMLElement) {
  if (!active || !element) return;
  element.focus();
  element.scrollIntoView({block:'nearest'});
}
function problem(cause: unknown) {
  const failure = cause as Failure;
  return failure.code === 'Conflict' ? 'Settings changed in another client. Your edits are kept here. Copy any changes you need, then reload the saved settings before trying again.' : failure.message || 'Could not save. Your edits are kept here.';
}
async function profile() {
  profileStatus = '';
  try { const result = await saveProfile(revision, name, avatar); if (result) { revision = result.revision; profileStatus = 'Profile saved.'; } }
  catch (cause) { profileStatus = problem(cause); }
  await tick(); revealFeedback(profileFeedback);
}
async function preferences() {
  preferencesStatus = '';
  try { const result = await savePreferences(revision, timezone, theme, level); if (result) { revision = result.revision; preferencesStatus = 'Preferences saved.'; } }
  catch (cause) { preferencesStatus = problem(cause); }
  await tick(); revealFeedback(preferencesFeedback);
}
async function findZones() {
  if (searching || busy) return;
  searching = true; searchStatus = ''; matches = [];
  try { matches = await searchTimezones(query.trim().replaceAll(' ', '_')); searchStatus = matches.length === 50 ? 'Showing the first 50 matches. Refine your search for more specific choices.' : matches.length ? `${matches.length} matching timezones.` : 'No matching timezones. Try a city, region or UTC.'; }
  catch (cause) { searchStatus = (cause as Failure).message || 'Timezone search is unavailable. Keep your current timezone or try again.'; }
  finally { searching = false; }
}
async function confirmReload() { reloadOpen = true; await tick(); revealFeedback(reloadPrompt); }
</script>
<section class="settings-panel">
  <div class="section-title"><div><p class="eyebrow">THIS COMMUNITY</p><h1 id={headingId} tabindex="-1">Settings</h1></div><button bind:this={reloadButton} onclick={confirmReload} disabled={busy}>Reload saved settings</button></div>
  <p class="muted">These settings belong to this community. Your profile is shared with people in your conversations; preferences are private. Device sessions and local labels are in Community settings.</p>
  {#if reloadOpen}<div class="banner" role="alert" tabindex="-1" bind:this={reloadPrompt}><div><p>Replace both forms with the saved settings? Unsaved edits will be discarded. Copy anything you want to keep first.</p><button disabled={busy} onclick={reload}>Confirm reload settings</button><button disabled={busy} onclick={async () => { reloadOpen = false; await tick(); revealFeedback(reloadButton); }}>Keep editing settings</button></div></div>{/if}
  <form onsubmit={event => { event.preventDefault(); profile(); }}>
    <h2>Profile</h2><label>Display name<input disabled={busy} bind:value={name} required maxlength="80" /></label>
    <label>Avatar<select disabled={busy} bind:value={avatar}>{#each Object.entries(avatars) as [value, symbol]}<option {value}>{symbol} {value}</option>{/each}</select></label>
    <p class="muted">Account type: {settings.profile.kind}. Display names do not change identity or permissions.</p>
    <button class="primary" disabled={busy}>Save profile</button>
    {#if profileStatus}<p role="status" tabindex="-1" bind:this={profileFeedback}>{profileStatus}</p>{/if}
  </form>
  <form onsubmit={event => { event.preventDefault(); preferences(); }}>
    <h2>Preferences</h2>
    <label>Search timezones<input disabled={busy || searching} bind:value={query} onkeydown={event => { if (event.key === 'Enter') { event.preventDefault(); if (!event.isComposing) findZones(); } }} maxlength="100" placeholder="City, region or UTC" /></label>
    <button type="button" disabled={busy || searching} onclick={findZones}>{searching ? 'Finding timezones…' : 'Find timezones'}</button>
    {#if searchStatus}<p role="status">{searchStatus}</p>{/if}
    {#if matches.length}<label>Matching timezones<select disabled={busy} onchange={event => timezone = event.currentTarget.value}><option value="" disabled selected>Choose a timezone</option>{#each matches as match}<option value={match}>{match.replaceAll('_',' ')}</option>{/each}</select></label>{/if}
    <label>Timezone<input disabled={busy} bind:value={timezone} required maxlength="100" placeholder="America/New_York" /></label>
    <label>Appearance<select disabled={busy} bind:value={theme}><option value="system">Follow system</option><option value="light">Light</option><option value="dark">Dark</option></select></label>
    <label>Notifications<select disabled={busy} bind:value={level}><option value="all">All unread messages</option><option value="mentions">Explicit mentions only</option><option value="none">None</option></select></label>
    <p class="muted">Controls attention badges and in-app notices. Mute overrides this per conversation. Forum replies do not implicitly mention you.</p>
    <button class="primary" disabled={busy}>Save preferences</button>
    {#if preferencesStatus}<p role="status" tabindex="-1" bind:this={preferencesFeedback}>{preferencesStatus}</p>{/if}
  </form>
</section>
