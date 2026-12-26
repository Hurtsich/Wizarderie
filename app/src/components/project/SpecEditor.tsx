import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useId, useMemo, useState, type CSSProperties, type FormEvent } from 'react';
import { useLocation } from 'react-router';
import { ApiError } from '../../api/client';
import { queryKeys, useSaveSpec } from '../../api/hooks';
import type { Actor, Spec } from '../../api/types';
import { actorName, byActor, dateLocale, t } from '../../i18n';
import { diffLines } from '../../lib/diff';
import { MarkdownText } from '../MarkdownText';
import { DiffView } from './DiffView';

const muted = { color: 'var(--wz-text-muted)' } as const;
const control: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius-sm)',
  maxWidth: '100%',
};
const primary: CSSProperties = {
  backgroundColor: 'var(--wz-accent)',
  color: 'var(--wz-text-inverse)',
  borderRadius: 'var(--wz-radius)',
};
const quiet: CSSProperties = {
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius)',
  color: 'var(--wz-text)',
};

/** What the draft started from: the version it was read at, and that version's text. */
interface Base {
  version: number;
  text: string;
}

/** The moment a version was saved, as the page's language writes it. */
export function savedAt(ms: number): string {
  return new Date(ms).toLocaleString(dateLocale(), {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

/**
 * Asks before the page is left with a draft that differs: the browser's own question when the tab is closed or
 * reloaded, and a confirmation when a link of the page is followed or the browser goes back or forward. The router
 * in use cannot block a navigation: a click is caught before it reaches it, and so is `popstate`, which comes when
 * the address has already moved, so a refusal walks the history back to the entry of the draft.
 */
function useLeaveGuard(dirty: boolean) {
  // Changes with each entry the router moves to: when the draft's page stays, the place to stay is read again.
  const { key } = useLocation();
  useEffect(() => {
    if (!dirty) return;
    const { pathname, href: address } = window.location;
    const state: unknown = window.history.state;
    const beforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
    };
    const onClick = (event: MouseEvent) => {
      const target = event.target instanceof Element ? event.target.closest('a[href]') : null;
      if (!target || target.getAttribute('target') === '_blank') return;
      const href = target.getAttribute('href') ?? '';
      if (!href.startsWith('/')) return;
      if (!window.confirm(t('projects.spec.leave'))) {
        event.preventDefault();
        event.stopPropagation();
      }
    };
    const onPopState = (event: PopStateEvent) => {
      // The draft stays on its own page: another entry of it, or the return from a refusal.
      if (window.location.pathname === pathname) return;
      if (window.confirm(t('projects.spec.leave'))) return;
      event.stopImmediatePropagation();
      const here = entryIndex(state);
      const there = entryIndex(event.state);
      if (here !== null && there !== null) window.history.go(here - there);
      // An entry the router did not number: how far it is cannot be told, so the draft's address is put back.
      else window.history.pushState(state, '', address);
    };
    window.addEventListener('beforeunload', beforeUnload);
    document.addEventListener('click', onClick, true);
    // In the capture phase, to run before the router's own listener, registered first.
    window.addEventListener('popstate', onPopState, true);
    return () => {
      window.removeEventListener('beforeunload', beforeUnload);
      document.removeEventListener('click', onClick, true);
      window.removeEventListener('popstate', onPopState, true);
    };
  }, [dirty, key]);
}

/** The position the router writes in a history entry, or null on an entry it did not write. */
function entryIndex(state: unknown): number | null {
  const index = (state as { idx?: unknown } | null)?.idx;
  return typeof index === 'number' ? index : null;
}

interface SpecEditorProps {
  /** Who is reading the page. */
  actor: Actor;
  slug: string;
  /** The current specification: version 0 and an empty text when the project has none. */
  spec: Spec;
  /** Asks the server for the specification again. */
  refresh: () => void;
  /** The user or the lead, on a project that is not archived. */
  canEdit: boolean;
  archived: boolean;
}

/**
 * The specification: its current text, and an editor that keeps the version and the text it started from. When
 * the project's version moves under the draft, or a save is refused as stale, the draft is kept and the banner
 * shows what the other changed; nothing is merged by the page (plan §9.3).
 */
export function SpecEditor({ slug, spec, refresh, canEdit, archived, actor }: SpecEditorProps) {
  const qc = useQueryClient();
  const save = useSaveSpec();
  const ids = useId();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');
  const [note, setNote] = useState('');
  const [base, setBase] = useState<Base>({ version: 0, text: '' });
  const [refused, setRefused] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const moved = editing && spec.version !== base.version;
  const crossed = editing && (moved || refused);
  const dirty = editing && draft !== base.text;
  useLeaveGuard(dirty);

  const sinceBase = useMemo(
    () => (moved ? diffLines(base.text, spec.text) : []),
    [moved, base.text, spec.text],
  );

  const open = () => {
    setBase({ version: spec.version, text: spec.text });
    setDraft(spec.text);
    setNote('');
    setRefused(false);
    setError(null);
    setEditing(true);
  };
  const close = () => {
    setEditing(false);
    setRefused(false);
    setError(null);
  };
  const carriedOver = () => {
    setBase({ version: spec.version, text: spec.text });
    setRefused(false);
    setError(null);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (crossed || save.isPending) return;
    setError(null);
    try {
      const saved = await save.mutateAsync({
        slug,
        text: draft,
        note: note.trim(),
        base_version: base.version,
      });
      qc.setQueryData(queryKeys.spec(slug), saved);
      close();
    } catch (err) {
      if (err instanceof ApiError && err.status === 409) {
        setRefused(true);
        refresh();
      } else {
        setError(err instanceof Error ? err.message : String(err));
      }
    }
  };

  return (
    <section data-component="spec" aria-labelledby={`${ids}-title`} className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id={`${ids}-title`} className="text-base font-semibold">
          {t('projects.spec.title')}
        </h3>
        {!editing && canEdit ? (
          <button type="button" className="px-3 py-1 text-sm" style={quiet} onClick={open}>
            {spec.version === 0 ? t('projects.spec.write') : t('projects.spec.edit')}
          </button>
        ) : null}
      </div>

      {!editing ? (
        <>
          <p className="text-xs" style={muted} data-spec-meta>
            {spec.version === 0
              ? t('projects.spec.none')
              : t('projects.spec.meta', {
                  version: spec.version,
                  by: byActor(spec.author, actor),
                  date: savedAt(spec.created_at),
                })}
            {archived ? ` ${t('projects.spec.archived')}` : ''}
          </p>
          {spec.version > 0 ? (
            <div data-spec-text>
              <MarkdownText text={spec.text} />
            </div>
          ) : null}
        </>
      ) : (
        <form onSubmit={submit} className="flex min-w-0 flex-col gap-3" data-spec-editor>
          {crossed ? (
            <div
              role="alert"
              data-spec-banner
              className="flex min-w-0 flex-col gap-2 p-3 text-sm"
              style={{
                backgroundColor: 'var(--wz-warning-soft)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-warning)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              <p className="font-semibold" style={{ color: 'var(--wz-warning)' }}>
                {moved
                  ? t('projects.spec.crossed', {
                      author: actorName(spec.author),
                      version: spec.version,
                      base: base.version,
                    })
                  : t('projects.spec.crossedUnknown', { base: base.version })}
              </p>
              {moved ? (
                <>
                  {spec.note ? (
                    <p style={muted}>{t('projects.spec.theirNote', { note: spec.note })}</p>
                  ) : null}
                  <p style={muted}>{t('projects.spec.sinceBase', { base: base.version })}</p>
                  <DiffView lines={sinceBase} label={t('projects.spec.sinceBaseLabel')} />
                </>
              ) : null}
              <p style={muted}>{t('projects.spec.crossedHelp')}</p>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  className="px-3 py-1 text-sm"
                  style={primary}
                  disabled={!moved}
                  onClick={carriedOver}
                >
                  {t('projects.spec.carried')}
                </button>
                <button type="button" className="px-3 py-1 text-sm" style={quiet} onClick={close}>
                  {t('projects.spec.drop')}
                </button>
              </div>
            </div>
          ) : null}

          <label className="flex min-w-0 flex-col gap-1 text-sm">
            <span>{t('projects.spec.text')}</span>
            <textarea
              rows={18}
              value={draft}
              className="w-full px-2 py-1 text-sm"
              style={{ ...control, fontFamily: 'var(--wz-font-mono)' }}
              onChange={(e) => setDraft(e.target.value)}
            />
          </label>
          <label className="flex min-w-0 flex-col gap-1 text-sm">
            <span>{t('projects.spec.note')}</span>
            <input
              type="text"
              value={note}
              maxLength={300}
              className="w-full px-2 py-1 text-sm"
              style={control}
              onChange={(e) => setNote(e.target.value.replace(/\n/g, ' '))}
            />
          </label>
          {error ? (
            <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
              {error}
            </p>
          ) : null}
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="submit"
              className="px-3 py-1 text-sm disabled:opacity-50"
              style={primary}
              disabled={crossed || save.isPending || !dirty}
            >
              {t('projects.spec.save', { version: base.version + 1 })}
            </button>
            <button type="button" className="px-3 py-1 text-sm" style={quiet} onClick={close}>
              {t('projects.spec.cancel')}
            </button>
            {dirty ? (
              <span className="text-xs" style={muted}>
                {t('projects.spec.unsaved')}
              </span>
            ) : null}
          </div>
        </form>
      )}
    </section>
  );
}
