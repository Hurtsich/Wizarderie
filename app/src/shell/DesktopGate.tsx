import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { ApiError, api } from '../api/client';
import { queryKeys } from '../api/hooks';
import type { Actor } from '../api/types';
import { t } from '../i18n';

/** How often the window asks the board who it is, reachable or not. */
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

/** Why the board does not answer, and the button that asks again at once. */
function Why({ failure, retry }: { failure: Failure; retry: () => void }) {
  return (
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
          onClick={retry}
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
  );
}

/**
 * Stands before the application's pages: the window has no token to type, so what stops it is said,
 * and asked again until it is gone. Once the board has answered, the pages stay: a server that stops
 * for a moment is said above them, and what is typed or running there is kept. Only a refusal of the
 * window's token takes them away, for they were read with it.
 */
export function DesktopGate({ children }: { children: ReactNode }) {
  const qc = useQueryClient();
  const [opened, setOpened] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  // Each try is one more: the next is asked for once this one has its answer.
  const [attempt, setAttempt] = useState(0);
  const down = useRef(false);

  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    void api<Actor>('GET', '/api/whoami')
      .then(
        (actor) => {
          if (!active) return;
          qc.setQueryData(queryKeys.whoami, actor);
          // Back after a failure: what the pages hold may be old.
          if (down.current) void qc.invalidateQueries();
          down.current = false;
          setFailure(null);
          setOpened(true);
        },
        (error: unknown) => {
          if (!active) return;
          const why = diagnose(error);
          down.current = true;
          setFailure(why);
          if (why.cause === 'denied') setOpened(false);
        },
      )
      .finally(() => {
        if (active) timer = setTimeout(() => setAttempt((n) => n + 1), RETRY_MS);
      });
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [attempt, qc]);

  const retry = () => setAttempt((n) => n + 1);

  if (!opened) {
    return (
      <main className="mx-auto flex min-h-screen max-w-md flex-col justify-center gap-3 p-6">
        <h1 className="text-2xl font-semibold">{t('app.name')}</h1>
        {failure ? <Why failure={failure} retry={retry} /> : null}
      </main>
    );
  }

  return (
    <>
      {failure ? (
        <div
          className="flex flex-col gap-2 px-4 py-3"
          style={{ borderBottom: '2px solid var(--wz-danger)', backgroundColor: 'var(--wz-surface)' }}
        >
          <Why failure={failure} retry={retry} />
        </div>
      ) : null}
      {children}
    </>
  );
}
