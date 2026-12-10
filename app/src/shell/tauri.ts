import type { Shell } from './index';

/** Stub until C15 wires the Tauri 2 desktop shell commands. */
export function available(): boolean {
  return false;
}

export const tauriShell: Shell = {
  async serverInfo() {
    throw new Error('Tauri shell is not available');
  },
  lead: null,
};
