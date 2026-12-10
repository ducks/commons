// Process-local only. Refuse a save rather than silently evicting unsent work.
export const draftLimits = { count:32, entryBytes:65536, totalBytes:262144 };
export class Drafts<T> {
  private entries = new Map<string, { value:T; bytes:number }>();
  get size() { return this.entries.size; }
  get(key: string): T | undefined { const value = this.entries.get(key)?.value; return value === undefined ? undefined : JSON.parse(JSON.stringify(value)); }
  delete(key: string) { this.entries.delete(key); }
  clear() { this.entries.clear(); }
  save(key: string, value:T) {
    const json = JSON.stringify(value), bytes = new TextEncoder().encode(json).length;
    const total = [...this.entries].reduce((sum,[id,item]) => sum + (id === key ? 0 : item.bytes), bytes);
    if (bytes > draftLimits.entryBytes || total > draftLimits.totalBytes || (!this.entries.has(key) && this.size >= draftLimits.count))
      throw { code:'DraftLimit', message:'Draft storage is full (32 drafts, 64 KiB each, 256 KiB per community). Stay here and copy, send or explicitly discard this draft before leaving.' };
    this.entries.set(key, { value:JSON.parse(json), bytes });
  }
}
export function submitShortcut(event: KeyboardEvent, composing: boolean): boolean {
  return event.key === 'Enter' && event.ctrlKey && !event.shiftKey && !event.altKey && !event.metaKey && !event.isComposing && !composing && event.keyCode !== 229;
}
