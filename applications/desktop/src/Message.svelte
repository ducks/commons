<script lang="ts">
import { content, timestamp, avatars } from './content';
import type { Envelope, Profile } from './types';
let { message, profile, references = [], profiles = {}, timezone = 'UTC', own = false, moderator = false, disabled = false, onreply, onedit, onhide }:
  { message: Envelope; profile?: Profile; references?: Envelope[]; profiles?: Record<string,Profile>; timezone?: string; own?: boolean; moderator?: boolean; disabled?: boolean;
    onreply?: (m: Envelope) => void; onedit?: (m: Envelope) => void; onhide?: (m: Envelope) => void } = $props();
let view = $derived(content(message));
let reference = $derived(references.find(item => item.base.id === message.base.reply_to && item.base.conversation_id === message.base.conversation_id));
let referenceText = $derived(reference && content(reference).editable ? `${profiles[reference.base.author_id]?.display_name || 'Member'}: ${content(reference).text.slice(0,240)}` : 'Referenced message unavailable in this window.');
</script>
<article class:hidden={message.base.hidden} data-message={message.base.id}>
  <div class="avatar" aria-hidden="true">{avatars[profile?.avatar || 'circle'] || '●'}</div>
  <div class="message-content">
    <header><strong>{profile?.display_name || (message.kind === 'system' ? 'System' : 'Member')}</strong>
      <span class="badge">{view.badge}</span><time datetime={new Date(message.base.created_at_ms).toISOString()}>{timestamp(message.base.created_at_ms, timezone)}</time>
      {#if message.base.revision > 1}<span class="muted">revised</span>{/if}
    </header>
    {#if message.base.reply_to}<small class="muted">Reply to {referenceText}</small>{/if}
    <p class="body">{view.text}</p>
    {#if view.editable}<div class="message-actions">
      {#if onreply}<button {disabled} onclick={() => onreply?.(message)}>Reply</button>{/if}
      {#if own && onedit}<button {disabled} onclick={() => onedit?.(message)}>Edit</button>{/if}
      {#if (own || moderator) && onhide}<button {disabled} onclick={() => onhide?.(message)}>Hide</button>{/if}
    </div>{/if}
  </div>
</article>
