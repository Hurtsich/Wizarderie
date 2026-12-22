import type { Shell } from './index';

const TOKEN_STORAGE_KEY = 'wzdr.token';

/** Takes `#<name>=…` out of the address, so that it stays neither on screen nor in the history. */
function takeFromHash(name: string): string | null {
  if (typeof window === 'undefined') return null;
  const rawHash = window.location.hash;
  if (!rawHash || rawHash.length <= 1) return null;

  const params = new URLSearchParams(rawHash.slice(1));
  const value = params.get(name);
  if (!value) return null;

  params.delete(name);
  const remaining = params.toString();
  const nextUrl = `${window.location.pathname}${window.location.search}${remaining ? `#${remaining}` : ''}`;
  window.history.replaceState(null, '', nextUrl);
  return value;
}

/** `#token=…`, for the test rigs and scripts that hold the token: the tool itself writes no such address. */
export function readTokenFromHash(): string | null {
  const token = takeFromHash('token');
  if (!token) return null;
  try {
    window.sessionStorage.setItem(TOKEN_STORAGE_KEY, token);
  } catch {
    // Ignore storage quota / privacy mode errors; token still applies for this load.
  }
  return token;
}

/** Trades a one-time code of `wzdr open` for the token, and keeps the token. Throws when the code is refused. */
export async function exchangeCode(code: string, server = window.location.origin): Promise<void> {
  const response = await fetch(`${server}/api/session`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ code }),
  });
  if (!response.ok) throw new Error(`code refused (${response.status})`);
  const { token } = (await response.json()) as { token: string };
  setStoredToken(token);
}

/** The exchange in flight: a code is spent by the first call, so every other one waits for it. */
let exchange: Promise<void> | null = null;
let codeRejected = false;

function takeCode(): void {
  const code = takeFromHash('code');
  if (!code) return;
  exchange = exchangeCode(code)
    .then(() => {
      codeRejected = false;
    })
    .catch(() => {
      codeRejected = true;
    })
    .finally(() => {
      exchange = null;
    });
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
  codeRejected = false;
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
    takeCode();
    if (exchange) await exchange;
    return { url, token: getStoredToken(), codeRejected };
  },
  lead: null,
  openExternal: null,
};
