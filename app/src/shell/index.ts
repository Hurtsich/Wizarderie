import { browserShell } from './browser';
import { available as tauriAvailable, tauriShell } from './tauri';

export interface ServerInfo {
  url: string;
  token: string;
  /** In a browser, the page's half of its session (`api/credential.ts`). */
  proof?: string;
  /** The address carried a one-time code the server refused. */
  codeRejected?: boolean;
}

export interface LeadTerminal {
  start(
    cols: number,
    rows: number,
    onData: (bytes: Uint8Array) => void,
  ): Promise<{ resumed: boolean }>;
  write(bytes: Uint8Array): Promise<void>;
  resize(cols: number, rows: number): Promise<void>;
  stop(): Promise<void>;
}

export interface Shell {
  /** The application's window: it is signed in by the shell, never by the page's form. */
  desktop: boolean;
  serverInfo(): Promise<ServerInfo>;
  /** Signs this page in from what was typed: a one-time code of `wzdr open`, or a token. Throws when refused. */
  signIn(typed: string, kind: 'code' | 'token'): Promise<void>;
  /** Leaves: the server closes the session of this page, and any token kept for it is forgotten. */
  signOut(): Promise<void>;
  /** Tells when another tab signed in or left; null where the page has no other tab. Returns the cleanup. */
  onSession: ((listen: (signedIn: boolean) => void) => () => void) | null;
  lead: LeadTerminal | null;
  /** Opens an http(s) address outside the application; null where the page itself can (a browser). */
  openExternal: ((url: string) => Promise<void>) | null;
}

/** Returns the active shell bridge (desktop Tauri shell or browser shell). */
export function getShell(): Shell {
  return tauriAvailable() ? tauriShell : browserShell;
}
