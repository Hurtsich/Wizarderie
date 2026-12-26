import { credential } from '../api/credential';
import type { SignedIn } from '../api/types';
import type { Shell } from './index';

const TOKEN_STORAGE_KEY = 'wzdr.token';
/**
 * The page's half of its session. `localStorage` belongs to one origin, port included, and every tab
 * of that origin reads it: a new tab is signed in, and another server of the same machine — which
 * the browser does hand the session's cookie to — never sees it.
 */
const PROOF_STORAGE_KEY = 'wzdr.proof';

function readProof(): string {
  if (typeof window === 'undefined') return '';
  try {
    return window.localStorage.getItem(PROOF_STORAGE_KEY) ?? '';
  } catch {
    return '';
  }
}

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
  // The entry's state stays: the router keeps its position in the history there.
  window.history.replaceState(window.history.state, '', nextUrl);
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

/**
 * Signs the page in: a code of `wzdr open` (spent once) or a token typed by hand, for the two halves
 * of a session. The server sets one as an `HttpOnly` cookie, which no script reads, this one included;
 * the other is kept here. The half of a session it replaces goes along, for the server to close it.
 */
export async function signIn(
  typed: string,
  kind: 'code' | 'token',
  server = window.location.origin,
): Promise<void> {
  const response = await fetch(`${server}/api/session`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...credential({ proof: readProof() }) },
    body: JSON.stringify(kind === 'code' ? { code: typed } : { token: typed }),
  });
  if (!response.ok) throw new Error(`sign in refused (${response.status})`);
  const { proof } = (await response.json()) as SignedIn;
  window.localStorage.setItem(PROOF_STORAGE_KEY, proof);
}

/** Leaves: this browser forgets its half, in every tab, and the server closes the session. */
export async function signOut(server = window.location.origin): Promise<void> {
  const proof = readProof();
  clearStoredToken();
  if (!proof) return;
  window.localStorage.removeItem(PROOF_STORAGE_KEY);
  try {
    await fetch(`${server}/api/session`, { method: 'DELETE', headers: credential({ proof }) });
  } catch {
    // Nobody holds that half any more, and a session left on a stopped server dies with it.
  }
}

/** Tells this tab that another one signed in or left; a tab that holds a token of its own is not concerned. */
function onSession(listen: (signedIn: boolean) => void): () => void {
  const changed = (event: StorageEvent) => {
    if (event.key !== null && event.key !== PROOF_STORAGE_KEY) return;
    if (getStoredToken() === '') listen(readProof() !== '');
  };
  window.addEventListener('storage', changed);
  return () => window.removeEventListener('storage', changed);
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
  desktop: false,
  async serverInfo() {
    const url = typeof window !== 'undefined' ? window.location.origin : '';
    takeCode();
    if (exchange) await exchange;
    return { url, token: getStoredToken(), proof: readProof(), codeRejected };
  },
  async signIn(typed, kind) {
    const url = (await browserShell.serverInfo()).url;
    await signIn(typed, kind, url);
  },
  async signOut() {
    const url = (await browserShell.serverInfo()).url;
    await signOut(url);
  },
  onSession,
  lead: null,
  openExternal: null,
};
