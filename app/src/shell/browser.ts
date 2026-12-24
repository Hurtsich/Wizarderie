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

/** Signs the page in: a code of `wzdr open` (spent once) or a token typed by hand, for the
 * server's session cookie — `HttpOnly`, so no script (this one included) ever holds the token. */
export async function signIn(
  typed: string,
  kind: 'code' | 'token',
  server = window.location.origin,
): Promise<void> {
  const response = await fetch(`${server}/api/session`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(kind === 'code' ? { code: typed } : { token: typed }),
  });
  if (!response.ok) throw new Error(`sign in refused (${response.status})`);
}

/** Leaves: the server closes the session the cookie stands for, and the stored token goes. */
export async function signOut(server = window.location.origin): Promise<void> {
  clearStoredToken();
  try {
    await fetch(`${server}/api/session`, { method: 'DELETE' });
  } catch {
    // The page still forgets its own copy; a session left on a stopped server dies with it.
  }
}

/** The exchange in flight: a code is spent by the first call, so every other one waits for it. */
let exchange: Promise<void> | null = null;
let codeRejected = false;

function takeCode(): void {
  const code = takeFromHash('code');
  if (!code) return;
  exchange = signIn(code, 'code')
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
  async signIn(typed, kind) {
    const url = (await browserShell.serverInfo()).url;
    await signIn(typed, kind, url);
  },
  async signOut() {
    const url = (await browserShell.serverInfo()).url;
    await signOut(url);
  },
  lead: null,
  openExternal: null,
};
