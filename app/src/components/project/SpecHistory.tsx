import { useQueryClient } from '@tanstack/react-query';
import { useId, useMemo, useState, type CSSProperties } from 'react';
import { queryKeys, useSaveSpec, useSpecVersion, useSpecVersions } from '../../api/hooks';
import type { SpecVersion } from '../../api/types';
import { actorName, t } from '../../i18n';
import { diffLines } from '../../lib/diff';
import { MarkdownText } from '../MarkdownText';
import { DiffView } from './DiffView';
import { savedAt } from './SpecEditor';

const muted = { color: 'var(--wz-text-muted)' } as const;
const quiet: CSSProperties = {
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius)',
  color: 'var(--wz-text)',
};

/** The note a restored version carries, written as data in English whatever the page's language. */
export function restoreNote(version: number): string {
  return `restores version ${version}`;
}

interface OpenedProps {
  slug: string;
  version: number;
  /** The version at the top of the history. */
  current: number;
  canRestore: boolean;
}

/** One version opened: what changed in it against the one before (nothing, for the first), or its whole text. */
function Opened({ slug, version, current, canRestore }: OpenedProps) {
  const qc = useQueryClient();
  const save = useSaveSpec();
  const [whole, setWhole] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const spec = useSpecVersion(slug, version);
  const before = useSpecVersion(slug, version > 1 ? version - 1 : null);

  const ready = spec.data !== undefined && (version === 1 || before.data !== undefined);
  const lines = useMemo(
    () => (ready ? diffLines(version === 1 ? '' : (before.data?.text ?? ''), spec.data?.text ?? '') : []),
    [ready, version, before.data, spec.data],
  );

  const restore = async () => {
    if (!spec.data) return;
    setError(null);
    try {
      const saved = await save.mutateAsync({
        slug,
        text: spec.data.text,
        note: restoreNote(version),
        base_version: current,
      });
      qc.setQueryData(queryKeys.spec(slug), saved);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      // A refusal as stale means the history moved: read it again.
      void qc.invalidateQueries({ queryKey: queryKeys.spec(slug) });
    }
  };

  if (spec.error || before.error) {
    return (
      <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
        {((spec.error ?? before.error) as Error).message}
      </p>
    );
  }
  if (!ready) {
    return (
      <p role="status" className="text-sm" style={muted}>
        {t('projects.history.loading')}
      </p>
    );
  }
  return (
    <div className="flex min-w-0 flex-col gap-2" data-version-open={version}>
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          aria-pressed={whole}
          className="px-2 py-0.5 text-xs"
          style={quiet}
          onClick={() => setWhole((value) => !value)}
        >
          {whole ? t('projects.history.showChanges') : t('projects.history.showWhole')}
        </button>
        {canRestore && version !== current ? (
          <button
            type="button"
            className="px-2 py-0.5 text-xs disabled:opacity-50"
            style={quiet}
            disabled={save.isPending}
            onClick={() => void restore()}
          >
            {t('projects.history.restore', { version })}
          </button>
        ) : null}
      </div>
      {error ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {error}
        </p>
      ) : null}
      {whole ? (
        <div data-version-text>
          <MarkdownText text={spec.data?.text ?? ''} />
        </div>
      ) : (
        <>
          <p className="text-xs" style={muted}>
            {version === 1 ? t('projects.history.againstNothing') : t('projects.history.against', { version: version - 1 })}
          </p>
          <DiffView lines={lines} label={t('projects.history.changes', { version })} />
        </>
      )}
    </div>
  );
}

interface SpecHistoryProps {
  slug: string;
  /** The user or the lead: the ones who may save a version. */
  canEdit: boolean;
  archived: boolean;
}

/** Every version of the specification, newest first; one opens on what changed in it. */
export function SpecHistory({ slug, canEdit, archived }: SpecHistoryProps) {
  const ids = useId();
  const versions = useSpecVersions(slug);
  const [opened, setOpened] = useState<number | null>(null);
  const list: SpecVersion[] = versions.data ?? [];
  const current = list.reduce((top, v) => Math.max(top, v.version), 0);

  if (list.length === 0) return null;
  return (
    <section data-component="spec-history" aria-labelledby={`${ids}-title`} className="flex min-w-0 flex-col gap-2">
      <h3 id={`${ids}-title`} className="text-base font-semibold">
        {t('projects.history.title')}
      </h3>
      <ol className="flex min-w-0 flex-col gap-1">
        {list.map((v) => {
          const isOpen = opened === v.version;
          return (
            <li
              key={v.version}
              data-version={v.version}
              className="flex min-w-0 flex-col gap-2 p-2"
              style={{
                backgroundColor: 'var(--wz-surface)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              <div className="flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-1 text-sm">
                <button
                  type="button"
                  aria-expanded={isOpen}
                  className="font-semibold underline-offset-2 hover:underline"
                  style={{ color: 'var(--wz-accent)' }}
                  onClick={() => setOpened(isOpen ? null : v.version)}
                >
                  {t('projects.history.version', { version: v.version })}
                </button>
                {v.version === current ? (
                  <span
                    className="px-1.5 text-xs"
                    style={{ backgroundColor: 'var(--wz-accent-soft)', color: 'var(--wz-accent)', borderRadius: 'var(--wz-radius-sm)' }}
                  >
                    {t('projects.history.current')}
                  </span>
                ) : null}
                <span className="text-xs" style={muted}>
                  {t('projects.history.by', { author: actorName(v.author), date: savedAt(v.created_at) })}
                </span>
                {v.note ? (
                  <span className="min-w-0" style={{ overflowWrap: 'anywhere' }}>
                    {v.note}
                  </span>
                ) : null}
              </div>
              {isOpen ? (
                <Opened slug={slug} version={v.version} current={current} canRestore={canEdit && !archived} />
              ) : null}
            </li>
          );
        })}
      </ol>
    </section>
  );
}
