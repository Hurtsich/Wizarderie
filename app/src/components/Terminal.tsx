import { useCallback, useEffect, useRef, useState } from 'react';
import { FitAddon } from '@xterm/addon-fit';
import { Terminal as XTerm } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { t } from '../i18n';
import type { LeadTerminal } from '../shell';

interface TerminalProps {
  lead: LeadTerminal;
}

const DEFAULT_COLS = 80;
const DEFAULT_ROWS = 24;

export function Terminal({ lead }: TerminalProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const xtermRef = useRef<XTerm | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const activeRef = useRef(false);

  const [status, setStatus] = useState<'starting' | 'running' | 'ended'>('starting');
  const [error, setError] = useState<string | null>(null);

  const startSession = useCallback(async () => {
    const xterm = xtermRef.current;
    const fitAddon = fitRef.current;
    if (!xterm || !fitAddon) return;

    setStatus('starting');
    setError(null);
    activeRef.current = false;

    try {
      fitAddon.fit();
    } catch {
      // Ignore fit errors in non-layout environments such as jsdom.
    }

    const dims = fitAddon.proposeDimensions();
    const cols = dims?.cols && dims.cols > 0 ? dims.cols : xterm.cols || DEFAULT_COLS;
    const rows = dims?.rows && dims.rows > 0 ? dims.rows : xterm.rows || DEFAULT_ROWS;

    try {
      let endedDuringStart = false;
      await lead.start(cols, rows, (bytes) => {
        if (bytes.length === 0) {
          endedDuringStart = true;
          activeRef.current = false;
          setStatus('ended');
          return;
        }
        xterm.write(bytes);
      });
      if (!endedDuringStart) {
        activeRef.current = true;
        setStatus('running');
        xterm.focus();
      }
    } catch (err) {
      activeRef.current = false;
      setStatus('ended');
      setError(err instanceof Error ? err.message : String(err));
    }
  }, [lead]);

  const handleStop = useCallback(async () => {
    activeRef.current = false;
    try {
      await lead.stop();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setStatus('ended');
    }
  }, [lead]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const resolvedFont =
      getComputedStyle(container).getPropertyValue('--wz-font-mono').trim() ||
      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace';

    // The terminal's colours are tokens (always dark); where the style gives nothing, xterm keeps its own.
    const style = getComputedStyle(container);
    const token = (name: string) => style.getPropertyValue(name).trim() || undefined;
    const xterm = new XTerm({
      cursorBlink: true,
      fontFamily: resolvedFont,
      fontSize: 13,
      theme: {
        background: token('--wz-terminal-bg'),
        foreground: token('--wz-terminal-text'),
        cursor: token('--wz-terminal-cursor'),
      },
    });
    const fitAddon = new FitAddon();
    xterm.loadAddon(fitAddon);
    xterm.open(container);

    xtermRef.current = xterm;
    fitRef.current = fitAddon;

    const encoder = new TextEncoder();
    const onDataDisp = xterm.onData((text) => {
      if (!activeRef.current) return;
      void lead.write(encoder.encode(text)).catch((err) => {
        activeRef.current = false;
        setStatus('ended');
        setError(err instanceof Error ? err.message : String(err));
      });
    });

    const onResizeDisp = xterm.onResize(({ cols, rows }) => {
      if (!activeRef.current) return;
      void lead.resize(cols, rows).catch(() => {
        // Ignore resize errors if the session has just exited.
      });
    });

    let resizeObserver: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(() => {
        try {
          fitAddon.fit();
        } catch {
          // Ignore fit errors when container is collapsed.
        }
      });
      resizeObserver.observe(container);
    }

    void startSession();

    return () => {
      activeRef.current = false;
      resizeObserver?.disconnect();
      onDataDisp.dispose();
      onResizeDisp.dispose();
      xterm.dispose();
      xtermRef.current = null;
      fitRef.current = null;
    };
  }, [lead, startSession]);

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <span style={{ color: 'var(--wz-text-muted)' }}>
          {status === 'starting' ? t('lead.starting') : status === 'ended' ? t('lead.ended') : ''}
        </span>
        <div className="flex items-center gap-2">
          {status === 'running' && (
            <button
              type="button"
              onClick={() => void handleStop()}
              className="cursor-pointer px-3 py-1 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('lead.stop')}
            </button>
          )}
          {status === 'ended' && (
            <button
              type="button"
              onClick={() => void startSession()}
              className="cursor-pointer px-3 py-1 text-xs font-semibold"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('lead.restart')}
            </button>
          )}
        </div>
      </div>

      {error && (
        <div
          role="alert"
          className="px-3 py-2 text-xs"
          style={{
            backgroundColor: 'var(--wz-danger-soft)',
            color: 'var(--wz-danger)',
            borderRadius: 'var(--wz-radius)',
          }}
        >
          {t('lead.error', { message: error })}
        </div>
      )}

      <div
        className="relative min-h-[24rem] flex-1 overflow-hidden"
        style={{
          backgroundColor: 'var(--wz-terminal-bg)',
          border: '1px solid var(--wz-border)',
          borderRadius: 'var(--wz-radius-lg)',
        }}
      >
        <div
          ref={containerRef}
          aria-label={t('lead.terminalLabel')}
          className="absolute inset-2 overflow-hidden"
        />
      </div>
    </div>
  );
}
