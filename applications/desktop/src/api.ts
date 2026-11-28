import { invoke } from '@tauri-apps/api/core';
export function request<T>(op: string, fields: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>('service', { request: { op, ...fields } });
}
// The host uses the smallest supported service page size. Aggregate a bounded
// display page without assuming an administrator's configured limits.
export async function page<T>(op: string, fields: Record<string, unknown> = {}, cursor = '') {
  const items: T[] = [];
  for (let i = 0; i < 20; i++) {
    const result = await request<{ items: T[]; next_cursor: string }>(op, { ...fields, cursor });
    items.push(...result.items);
    cursor = result.next_cursor;
    if (!cursor) break;
  }
  return { items, next_cursor: cursor };
}
