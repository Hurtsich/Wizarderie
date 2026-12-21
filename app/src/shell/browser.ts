import type { Shell } from './index';

const TOKEN_STORAGE_KEY = 'wzdr.token';

/** Reads `#token=...` from the URL hash, persists it in sessionStorage, and strips it from the URL. */
export function readTokenFromHash(): string | null {
  if (typeof window === 'undefined') return null;
  const rawHash = window.location.hash;
  if (!rawHash || rawHash.length <= 1) return null;

  const params = new URLSearchParams(rawHash.slice(1));
  const token = params.get('token');
  if (!token) return null;

  try {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, token);
  } catch {
    // Ignore storage quota / privacy mode errors; token still applies for this load.
  }

  params.delete('token');
  const remaining = params.toString();
  const nextUrl = `${window.location.pathname}${window.location.search}${remaining ? `#${remaining}` : ''}`;
  window.history.replaceState(null, '', nextUrl);
  return token;
}

export function getStoredToken(): string {
  const fromHash = readTokenFromHash();
  if (fromHash) return fromHash;
  if (typeof window === 'undefined') return '';
  try {
    return window.sessionStorage.getItem(TOKEN_STORAGE_KEY) ?? '';
  } catch {
    return '';
  }
}

export function setStoredToken(token: string): void {
  if (typeof window === 'undefined') return;
  const trimmed = token.trim();
  if (trimmed) {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, trimmed);
  } else {
    window.sessionStorage.removeItem(TOKEN_STORAGE_KEY);
  }
}

export function clearStoredToken(): void {
  if (typeof window === 'undefined') return;
  window.sessionStorage.removeItem(TOKEN_STORAGE_KEY);
}

export const browserShell: Shell = {
  async serverInfo() {
    const url = typeof window !== 'undefined' ? window.location.origin : '';
    return { url, token: getStoredToken() };
  },
  lead: null,
  openExternal: null,
};
