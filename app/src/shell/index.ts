import { browserShell } from './browser';
import { available as tauriAvailable, tauriShell } from './tauri';

export interface ServerInfo {
  url: string;
  token: string;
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
  serverInfo(): Promise<ServerInfo>;
  lead: LeadTerminal | null;
}

/** Returns the active shell bridge (desktop Tauri shell or browser shell). */
export function getShell(): Shell {
  return tauriAvailable() ? tauriShell : browserShell;
}
