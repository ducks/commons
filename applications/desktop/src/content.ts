import type { Envelope } from './types';
export function content(message: Envelope): { text: string; badge: string; editable: boolean } {
  if (message.base.hidden) return { text: 'Message hidden', badge: 'Hidden', editable: false };
  const unsupported = { text: 'Unsupported message. Update Commons to view this content.', badge: 'Unsupported', editable: false };
  if (message.payload_version !== 1) return unsupported;
  let data;
  try { data = JSON.parse(message.payload_json); } catch { return unsupported; }
  if (!data || typeof data !== 'object' || Array.isArray(data)) return unsupported;
  if ((message.kind === 'user' || message.kind === 'bot') && typeof data.text === 'string') {
    const fields = message.kind === 'user' ? ['text'] : ['text', 'invocation_id'];
    if (Object.keys(data).some(key => !fields.includes(key))) return unsupported;
    return { text: data.text, badge: message.kind === 'bot' ? 'Bot' : 'Human', editable: true };
  }
  if (message.kind === 'system') {
    if (data.event === 'topic_state_changed' && typeof data.closed === 'boolean')
      return { text: data.closed ? 'Topic closed' : 'Topic reopened', badge: 'System', editable: false };
    if (data.event === 'topic_renamed' && typeof data.title === 'string')
      return { text: `Topic renamed to ${data.title}`, badge: 'System', editable: false };
    if (data.event === 'message_hidden') return { text: 'A message was hidden', badge: 'System', editable: false };
  }
  return unsupported;
}
export function timestamp(ms: number, timezone: string): string {
  try { return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short', timeZone: timezone }).format(ms); }
  catch { return `${new Date(ms).toISOString()} (UTC fallback)`; }
}
export const avatars: Record<string, string> = { circle: '●', square: '■', triangle: '▲', diamond: '◆' };
