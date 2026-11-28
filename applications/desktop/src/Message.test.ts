import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render } from '@testing-library/svelte';
import Message from './Message.svelte';
import { content, timestamp } from './content';
import type { Envelope } from './types';
afterEach(cleanup);
const base = { id: 'm', conversation_id: 'c', author_id: 'human', position: 1, revision: 1, hidden: false, reply_to: '', created_at_ms: 0 };
const message = (kind: string, payload: object): Envelope => ({ base, kind, payload_version: 1, payload_json: JSON.stringify(payload) });
describe('shared message rendering', () => {
  it('renders hostile names and bodies as text with trusted provenance', () => {
    const hostile = '<img src=x onerror="window.pwned=true"> [click](javascript:alert(1))';
    const view = render(Message, { message: message('user', { text: hostile }), profile: { principal_id: 'human', kind: 'human', display_name: 'System<script>bad()</script>', avatar: 'circle' } });
    expect(view.container.textContent).toContain(hostile);
    expect(view.container.textContent).toContain('Human');
    expect(view.container.querySelector('script,img,a,iframe')).toBeNull();
  });
  it('does not expose hidden or unknown payloads', () => {
    for (const envelope of [message('future', { secret: 'private body' }), { ...message('user', { text: 'private body' }), payload_version: 99 }, { ...message('user', { text: 'private body' }), base: { ...base, hidden: true } }]) {
      const view = render(Message, { message: envelope });
      expect(view.container.textContent).not.toContain('private body');
      view.unmount();
    }
  });
  it('distinguishes bot and system messages without executable markup', () => {
    expect(content(message('bot', { text: 'hello', invocation_id: '' })).badge).toBe('Bot');
    expect(content(message('system', { event: 'topic_state_changed', closed: true })).text).toBe('Topic closed');
    expect(content(message('user', { text: 'body', author: 'system' })).badge).toBe('Unsupported');
  });
  it('applies the saved timezone and explicitly falls back for unavailable zones', () => {
    expect(timestamp(0, 'America/New_York')).not.toBe(timestamp(0, 'UTC'));
    expect(timestamp(0, 'invalid')).toContain('UTC fallback');
  });
});
