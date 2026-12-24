import { useState } from 'react';
import type { Deliverable } from '../../api/types';
import { t } from '../../i18n';
import { openDeliverable } from './openDeliverable';

/** A delivered file's name, which opens it, and the button that copies where it is. */
export function DeliveredFile({ file }: { file: Deliverable }) {
  const [copied, setCopied] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  if (!file.path) {
    return (
      <span className="flex flex-wrap items-baseline gap-x-2">
        <span className="font-mono" style={{ overflowWrap: 'anywhere' }}>
          {file.file}
        </span>
        <span style={{ color: 'var(--wz-text-muted)' }}>{t('deliverables.gone')}</span>
      </span>
    );
  }

  const path = file.path;
  const open = () => {
    setFailure(null);
    openDeliverable(file).catch((error: unknown) =>
      setFailure(error instanceof Error ? error.message : String(error)),
    );
  };
  const copy = async () => {
    setFailure(null);
    try {
      await navigator.clipboard.writeText(path);
      setCopied(true);
    } catch {
      // No clipboard here: the path is said, to be selected by hand.
      setFailure(path);
    }
  };

  return (
    <span className="flex min-w-0 flex-col gap-0.5">
      <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
        <button
          type="button"
          onClick={open}
          title={file.download ? t('deliverables.download') : t('deliverables.open')}
          className="min-w-0 cursor-pointer py-1 text-left font-mono underline"
          style={{ color: 'var(--wz-accent)', overflowWrap: 'anywhere' }}
        >
          {file.file}
        </button>
        <button
          type="button"
          onClick={() => void copy()}
          title={path}
          aria-label={t('deliverables.copyPathOf', { file: file.file })}
          className="shrink-0 cursor-pointer px-2 py-1 font-medium"
          style={{
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-sm)',
            color: 'var(--wz-text-muted)',
          }}
        >
          {copied ? t('deliverables.copied') : t('deliverables.copyPath')}
        </button>
      </span>
      {failure ? (
        <span role="alert" style={{ color: 'var(--wz-danger)', overflowWrap: 'anywhere' }}>
          {failure}
        </span>
      ) : null}
    </span>
  );
}
