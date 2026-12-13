import { Platform } from 'react-native';

import { tokenStore } from './tokenStore';

export const API_URL = (process.env.EXPO_PUBLIC_API_URL ?? 'http://localhost:8080').replace(/\/$/, '') + '/api/v1';

const isWeb = Platform.OS === 'web';
const CSRF_COOKIE = 'elosung_csrf';

export type Role = 'ADMIN' | 'STORE_MANAGER' | 'MARKETER' | 'CUSTOMER';

export type Me = {
  id: string;
  role: Role;
  full_name: string;
  email: string | null;
  username: string | null;
  store_id: string | null;
  preferred_language: 'en' | 'rw';
};

type TokenResponse = {
  access_token: string;
  access_expires_at: string;
  refresh_token?: string;
  user: Me;
};

/** API failure with the server's stable error code; screens translate codes, not messages. */
export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
    public field?: string,
  ) {
    super(message);
  }
}

let accessToken: string | null = null;
let onSessionLost: (() => void) | null = null;

/** Called when refresh fails, so the app can return to sign-in. */
export function setSessionLostHandler(fn: (() => void) | null) {
  onSessionLost = fn;
}

function csrfToken(): string | undefined {
  if (!isWeb || typeof document === 'undefined') return undefined;
  const hit = document.cookie.split('; ').find((c) => c.startsWith(`${CSRF_COOKIE}=`));
  return hit?.slice(CSRF_COOKIE.length + 1);
}

async function parse(res: Response): Promise<unknown> {
  const text = await res.text();
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

function toError(status: number, body: unknown): ApiError {
  const err = (body as { error?: { code?: string; message?: string; field?: string } } | null)?.error;
  return new ApiError(status, err?.code ?? 'http_error', err?.message ?? `HTTP ${status}`, err?.field);
}

async function raw(path: string, init: RequestInit & { json?: unknown } = {}): Promise<Response> {
  const headers = new Headers(init.headers);
  if (init.json !== undefined) headers.set('Content-Type', 'application/json');
  if (accessToken) headers.set('Authorization', `Bearer ${accessToken}`);
  return fetch(`${API_URL}${path}`, {
    ...init,
    headers,
    body: init.json !== undefined ? JSON.stringify(init.json) : init.body,
    credentials: isWeb ? 'include' : 'omit',
  });
}

let refreshing: Promise<Me | null> | null = null;

/** Exchanges the stored refresh token (mobile) or cookie (web) for a new access token. */
export function refreshSession(): Promise<Me | null> {
  refreshing ??= (async () => {
    try {
      const stored = isWeb ? undefined : await tokenStore.get();
      // No session to resume: mobile has no stored token, web has no CSRF cookie (set with the session).
      if (isWeb ? !csrfToken() : !stored) return null;
      const headers: Record<string, string> = {};
      const csrf = csrfToken();
      if (csrf) headers['X-CSRF-Token'] = csrf;
      const res = await fetch(`${API_URL}/auth/refresh`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', ...headers },
        body: JSON.stringify(isWeb ? {} : { refresh_token: stored }),
        credentials: isWeb ? 'include' : 'omit',
      });
      if (!res.ok) {
        await clearSession();
        return null;
      }
      return await accept((await parse(res)) as TokenResponse);
    } catch {
      // Network failure: keep the stored token so a later attempt can succeed.
      return null;
    } finally {
      refreshing = null;
    }
  })();
  return refreshing;
}

async function accept(t: TokenResponse): Promise<Me> {
  accessToken = t.access_token;
  if (!isWeb && t.refresh_token) await tokenStore.set(t.refresh_token);
  return t.user;
}

async function clearSession() {
  accessToken = null;
  if (!isWeb) await tokenStore.clear();
}

/** Request with one transparent retry after refreshing an expired access token. */
async function request(path: string, init: RequestInit & { json?: unknown } = {}): Promise<Response> {
  let res = await raw(path, init);
  if (res.status === 401 && !path.startsWith('/auth/')) {
    const user = await refreshSession();
    if (!user) {
      onSessionLost?.();
      throw toError(401, await parse(res));
    }
    res = await raw(path, init);
  }
  return res;
}

export async function api<T>(path: string, init: RequestInit & { json?: unknown } = {}): Promise<T> {
  const res = await request(path, init);
  const body = await parse(res);
  if (!res.ok) throw toError(res.status, body);
  return body as T;
}

/** Binary GET (PDF, XLSX). */
export async function apiBytes(path: string): Promise<ArrayBuffer> {
  const res = await request(path);
  if (!res.ok) throw toError(res.status, await parse(res));
  return res.arrayBuffer();
}

/** Query string from defined, non-empty values. */
export function qs(params: Record<string, string | number | boolean | null | undefined>): string {
  const parts = Object.entries(params)
    .filter(([, v]) => v !== undefined && v !== null && v !== '')
    .map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(String(v))}`);
  return parts.length ? `?${parts.join('&')}` : '';
}

export async function login(identifier: string, password: string): Promise<Me> {
  const t = await api<TokenResponse>('/auth/login', {
    method: 'POST',
    json: { identifier, password, client: isWeb ? 'web' : 'mobile' },
  });
  return accept(t);
}

export async function logout(): Promise<void> {
  const stored = isWeb ? undefined : await tokenStore.get();
  const csrf = csrfToken();
  try {
    await raw('/auth/logout', {
      method: 'POST',
      json: isWeb ? {} : { refresh_token: stored },
      headers: csrf ? { 'X-CSRF-Token': csrf } : undefined,
    });
  } finally {
    await clearSession();
  }
}
