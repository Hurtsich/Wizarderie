import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { ApiError, api } from '../api/client';
import type { Actor } from '../api/types';
import { t } from '../i18n';

/** How long a window that cannot reach the board waits before it asks again. */
export const RETRY_MS = 3000;

type Cause = 'stopped' | 'binaryMissing' | 'startFailed' | 'denied' | 'refused' | 'unknown';

interface Failure {
  cause: Cause;
  detail: string;
}

/** The causes the shell names before the colon (`app/src-tauri/src/server.rs`). */
const SHELL_CAUSES: Record<string, Cause> = {
  server_stopped: 'stopped',
  binary_missing: 'binaryMissing',
  start_failed: 'startFailed',
};

function diagnose(error: unknown): Failure {
  // The shell's own refusal crosses the IPC as a string.
  if (typeof error === 'string') {
    const [head] = error.split(':');
    return { cause: SHELL_CAUSES[head ?? ''] ?? 'unknown', detail: error };
  }
  const detail = error instanceof Error ? error.message : String(error);
  // The server answered, and said no.
  if (error instanceof ApiError) return { cause: 'denied', detail };
  // The shell reached the server, the window's own request got no readable answer: an origin the
  // server refuses is answered without the headers that would let the page read why.
  return { cause: 'refused', detail: `${window.location.origin} — ${detail}` };
}

const SENTENCES = {
  stopped: 'connection.stopped',
  binaryMissing: 'connection.binaryMissing',
  startFailed: 'connection.startFailed',
  denied: 'connection.denied',
  refused: 'connection.refused',
  unknown: 'connection.unknown',
} as const;

/**
 * Stands before the application's pages until the board answers: the window has no token to type, so
 * what stops it is said, and asked again until it is gone. `children` calls `lost` when the board
 * stops answering it.
 */
export function DesktopGate({ children }: { children: (lost: () => void) => ReactNode }) {
  const qc = useQueryClient();
  const [up, setUp] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  // Each try is one more: the next is asked for once this one has its answer.
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (up) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    api<Actor>('GET', '/api/whoami').then(
      () => {
        if (!active) return;
        setFailure(null);
        setUp(true);
      },
      (error: unknown) => {
        if (!active) return;
        setFailure(diagnose(error));
        timer = setTimeout(() => setAttempt((n) => n + 1), RETRY_MS);
      },
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [up, attempt]);

  const lost = useCallback(() => {
    qc.clear();
    setUp(false);
  }, [qc]);

  if (up) return children(lost);

  return (
    <main className="mx-auto flex min-h-screen max-w-md flex-col justify-center gap-3 p-6">
      <h1 className="text-2xl font-semibold">{t('app.name')}</h1>
      {failure ? (
        <>
          <p className="text-sm font-medium">{t('connection.title')}</p>
          <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
            {t(SENTENCES[failure.cause])}
          </p>
          <code className="break-all font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
            {failure.detail}
          </code>
          <div>
            <button
              type="button"
              onClick={() => setAttempt((n) => n + 1)}
              className="cursor-pointer px-4 py-2 text-sm font-semibold"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('connection.retry')}
            </button>
          </div>
        </>
      ) : null}
    </main>
  );
}
