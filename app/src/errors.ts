import { ApiError } from './api/client';
import type { Dictionary } from './i18n/en';

/** User-facing text for a failed request: translated by error code, else the server's message. */
export function errorText(t: Dictionary, err: unknown): string {
  if (err instanceof ApiError) {
    const known = (t.errors as Record<string, string>)[err.code];
    if (known) return known;
    if (err.status === 403) return t.errors.forbidden;
    if (err.status === 404) return t.errors.not_found;
    return err.message || t.common.error;
  }
  if (err instanceof TypeError) return t.errors.network;
  return t.common.error;
}
