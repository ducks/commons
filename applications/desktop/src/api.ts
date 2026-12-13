import { invoke } from '@tauri-apps/api/core';
export function scopedClient(connection: string) {
  const request = <T>(op: string, fields: Record<string, unknown> = {}): Promise<T> =>
    invoke<T>('service', { connection, request: { op, ...fields } });
  async function page<T>(op: string, fields: Record<string, unknown> = {}, cursor = '') {
    const items: T[] = [];
    for (let i = 0; i < 20; i++) {
      const result = await request<{ items: T[]; next_cursor: string }>(op, { ...fields, cursor });
      items.push(...result.items); cursor = result.next_cursor;
      if (!cursor) break;
    }
    return { items, next_cursor: cursor };
  }
  return { request, page };
}
export const { request, page } = scopedClient('local');
export function manage<T>(op: string, fields: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>('connections', { command: { op, ...fields } });
}
export type ConnectionInfo = { id: string; origin: string; label: string; node_id: string; community_id: string; principal_id: string; remembered: boolean; storage_pending: boolean; removing: boolean; credential_slot: string; replacement_pending: boolean; replacement_invite: string; replacement_slot: string; cleanup_slot: string; cleanup_revoked: boolean };
export type Discovery = { node_id: string; community_id: string; protocol_version: number; capabilities: string[] };
