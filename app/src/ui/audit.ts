import type { AuditEntry } from '../api/types';

/** Fields that differ between the old and new row; all fields for an insert or delete. */
export function changedFields(e: Pick<AuditEntry, 'old_values' | 'new_values'>): { key: string; before?: unknown; after?: unknown }[] {
  const before = e.old_values ?? {};
  const after = e.new_values ?? {};
  const keys = [...new Set([...Object.keys(before), ...Object.keys(after)])].sort();
  return keys
    .filter((k) => !e.old_values || !e.new_values || JSON.stringify(before[k]) !== JSON.stringify(after[k]))
    .filter((k) => k !== 'updated_at')
    .map((k) => ({ key: k, before: e.old_values ? before[k] : undefined, after: e.new_values ? after[k] : undefined }));
}
