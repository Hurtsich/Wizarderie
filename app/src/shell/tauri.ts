import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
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
    const channel = new Channel<number[]>((bytes) => {
      onData(new Uint8Array(bytes));
    });
    const res = await invoke<LeadStartedResponse>('lead_start', {
      cols,
      rows,
      onData: channel,
    });
    if (res.scrollback.length > 0) {
      onData(new Uint8Array(res.scrollback));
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
  async serverInfo() {
    return invoke<ServerInfo>('server_info');
  },
  lead: tauriLead,
};
