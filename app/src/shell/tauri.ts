import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { clearStoredToken, setStoredToken } from './browser';
import type { LeadTerminal, ServerInfo, Shell } from './index';

interface LeadStartedResponse {
  resumed: boolean;
  scrollback: number[];
}

export function available(): boolean {
  return isTauri();
}

const tauriLead: LeadTerminal = {
  async start(cols, rows, onData) {
    let ready = false;
    const pending: Uint8Array[] = [];
    const channel = new Channel<number[]>((bytes) => {
      const chunk = new Uint8Array(bytes);
      if (!ready) {
        pending.push(chunk);
        return;
      }
      onData(chunk);
    });
    const res = await invoke<LeadStartedResponse>('lead_start', {
      cols,
      rows,
      onData: channel,
    });
    if (res.scrollback.length > 0) {
      onData(new Uint8Array(res.scrollback));
    }
    ready = true;
    for (const chunk of pending) {
      onData(chunk);
    }
    return { resumed: res.resumed };
  },
  async write(bytes) {
    await invoke('lead_write', { data: Array.from(bytes) });
  },
  async resize(cols, rows) {
    await invoke('lead_resize', { cols, rows });
  },
  async stop() {
    await invoke('lead_stop');
  },
};

export const tauriShell: Shell = {
  desktop: true,
  async serverInfo() {
    return invoke<ServerInfo>('server_info');
  },
  // The desktop shell hands its token over IPC: what is typed here is only kept for the tab, as
  // the test rigs do with `#token=`.
  async signIn(typed) {
    setStoredToken(typed);
  },
  async signOut() {
    clearStoredToken();
  },
  onSession: null,
  lead: tauriLead,
  async openExternal(url) {
    await invoke('open_external', { url });
  },
};
