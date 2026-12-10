import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Terminal } from './Terminal';
import en from '../i18n/en.json';
import type { LeadTerminal } from '../shell';

const xtermState = vi.hoisted(() => ({
  written: [] as Uint8Array[],
  fontFamily: '' as string,
  onDataCb: null as ((data: string) => void) | null,
  onResizeCb: null as ((size: { cols: number; rows: number }) => void) | null,
  proposeCols: 100,
  proposeRows: 30,
}));

vi.mock('@xterm/xterm', () => {
  class MockTerminal {
    cols = 80;
    rows = 24;
    constructor(opts?: { fontFamily?: string }) {
      xtermState.fontFamily = opts?.fontFamily ?? '';
    }
    loadAddon() {}
    open() {}
    focus() {}
    dispose() {}
    write(data: Uint8Array) {
      xtermState.written.push(data);
    }
    onData(cb: (data: string) => void) {
      xtermState.onDataCb = cb;
      return { dispose: () => {} };
    }
    onResize(cb: (size: { cols: number; rows: number }) => void) {
      xtermState.onResizeCb = cb;
      return { dispose: () => {} };
    }
  }
  return { Terminal: MockTerminal };
});

vi.mock('@xterm/addon-fit', () => {
  class MockFitAddon {
    activate() {}
    dispose() {}
    fit() {}
    proposeDimensions() {
      return { cols: xtermState.proposeCols, rows: xtermState.proposeRows };
    }
  }
  return { FitAddon: MockFitAddon };
});

afterEach(() => {
  cleanup();
  xtermState.written = [];
  xtermState.onDataCb = null;
  xtermState.onResizeCb = null;
});

describe('Terminal', () => {
  it('t05_terminal_writes_bytes_sends_keystrokes_and_size_and_shows_restart_on_end', async () => {
    let pushBytes: ((bytes: Uint8Array) => void) | null = null;
    const start = vi.fn(
      async (_cols: number, _rows: number, onData: (bytes: Uint8Array) => void) => {
        pushBytes = onData;
        return { resumed: false };
      },
    );
    const write = vi.fn(async () => {});
    const resize = vi.fn(async () => {});
    const stop = vi.fn(async () => {});
    const fakeLead: LeadTerminal = { start, write, resize, stop };

    render(<Terminal lead={fakeLead} />);

    await waitFor(() => {
      expect(start).toHaveBeenCalledWith(100, 30, expect.any(Function));
    });

    const payload = new TextEncoder().encode('hello from pty');
    pushBytes!(payload);
    expect(xtermState.written).toEqual([payload]);

    xtermState.onDataCb?.('ls\n');
    await waitFor(() => {
      expect(write).toHaveBeenCalledWith(new TextEncoder().encode('ls\n'));
    });

    xtermState.onResizeCb?.({ cols: 120, rows: 40 });
    await waitFor(() => {
      expect(resize).toHaveBeenCalledWith(120, 40);
    });

    // Empty byte slice signals EOF / process exit.
    pushBytes!(new Uint8Array(0));
    await waitFor(() => {
      expect(screen.getByText(en['lead.ended'])).toBeTruthy();
      expect(screen.getByRole('button', { name: en['lead.restart'] })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole('button', { name: en['lead.restart'] }));
    await waitFor(() => {
      expect(start).toHaveBeenCalledTimes(2);
    });
    expect(xtermState.fontFamily).not.toContain('var(');
  });

  it('t06_terminal_stays_ended_when_eof_arrives_before_start_resolves', async () => {
    const start = vi.fn(
      async (_cols: number, _rows: number, onData: (bytes: Uint8Array) => void) => {
        onData(new Uint8Array(0));
        return { resumed: false };
      },
    );
    const fakeLead: LeadTerminal = {
      start,
      write: vi.fn(async () => {}),
      resize: vi.fn(async () => {}),
      stop: vi.fn(async () => {}),
    };

    render(<Terminal lead={fakeLead} />);

    await waitFor(() => {
      expect(screen.getByText(en['lead.ended'])).toBeTruthy();
      expect(screen.getByRole('button', { name: en['lead.restart'] })).toBeTruthy();
    });
    expect(screen.queryByRole('button', { name: en['lead.stop'] })).toBeNull();
  });
});
