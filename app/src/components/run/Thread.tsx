import { memo, useLayoutEffect, useRef, useState } from 'react';
import { useRunLog, useRunTranscript } from '../../api/hooks';
import type { Entry, Run } from '../../api/types';
import { t } from '../../i18n';
import { visible } from '../../lib/visible';
import { formatShortTime } from '../CardTile';
import { FoldMark } from '../FoldMark';
import { MarkdownText } from '../MarkdownText';
import { StateMark } from '../StateMark';
import { actionText } from './actionText';

const MUTED = { color: 'var(--wz-text-muted)' };
const RAW_LINES = 200;

function Printed({ text }: { text: string }) {
  return (
    <pre
      className="overflow-auto p-2 font-mono text-xs"
      style={{
        maxHeight: '20rem',
        backgroundColor: 'var(--wz-bg)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-sm)',
        color: 'var(--wz-text)',
        whiteSpace: 'pre-wrap',
        overflowWrap: 'anywhere',
      }}
    >
      {text.split('\n').map(visible).join('\n')}
    </pre>
  );
}

function Cut({ count }: { count: number }) {
  return count > 0 ? <p style={MUTED}>{t('thread.cut', { count })}</p> : null;
}

type Did = Extract<Entry, { kind: 'did' }>;

function Action({ entry, active }: { entry: Did; active: boolean }) {
  const [open, setOpen] = useState(false);
  const { label, about } = actionText('thread', entry.action);
  // A command is shown whole once unfolded: its line holds the agent's words for it, or its first line.
  const command = entry.action.action === 'runs' ? entry.action.command : null;
  const inWords = entry.action.action === 'runs' && entry.action.about != null;
  const folded = command !== null || entry.output !== '';
  const line = (
    <>
      <span className="shrink-0 font-medium" style={{ color: 'var(--wz-text)' }}>
        {label}
      </span>
      <span className={`min-w-0 flex-1 truncate ${inWords ? '' : 'font-mono'}`} style={MUTED}>
        {about}
      </span>
      {entry.answered === 'failed' ? (
        <span className="shrink-0 font-medium" style={{ color: 'var(--wz-danger)' }}>
          <StateMark shape="cross" />
          {t('thread.failed')}
        </span>
      ) : null}
      {entry.answered === 'not_yet' ? (
        <span className="shrink-0" style={active ? { color: 'var(--wz-info)' } : MUTED}>
          {active ? <StateMark shape="circle" /> : null}
          {t(active ? 'thread.running' : 'thread.unanswered')}
        </span>
      ) : null}
    </>
  );
  // As far in as a line with its chevron.
  if (!folded) return <div className="flex min-w-0 items-baseline gap-2 pl-5">{line}</div>;
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((is) => !is)}
        className="flex w-full min-w-0 cursor-pointer items-baseline gap-2 text-left"
      >
        <FoldMark open={open} />
        {line}
      </button>
      {open ? (
        <div className="flex flex-col gap-1 pl-5">
          {command !== null ? <Printed text={`$ ${command}`} /> : null}
          {entry.output !== '' ? (
            <Printed text={entry.output} />
          ) : (
            <p style={MUTED}>{t(entry.answered === 'not_yet' ? 'thread.noAnswerYet' : 'thread.silent')}</p>
          )}
          <Cut count={entry.cut} />
        </div>
      ) : null}
    </div>
  );
}

/** An entry that did not move keeps its object from one reading to the next: it is not drawn again. */
const Line = memo(function Line({ entry, active }: { entry: Entry; active: boolean }) {
  switch (entry.kind) {
    case 'said':
      return <MarkdownText text={entry.text} showHidden />;
    case 'did':
      return <Action entry={entry} active={active} />;
    case 'printed':
      return (
        <div className="flex flex-col gap-1">
          <Printed text={entry.text} />
          <Cut count={entry.cut} />
        </div>
      );
    case 'trouble':
      return (
        <p style={{ color: 'var(--wz-danger)', overflowWrap: 'anywhere' }}>
          <StateMark shape="cross" />
          {t('thread.trouble', { text: visible(entry.text) })}
        </p>
      );
    case 'turn':
      return (
        <p className="pt-1" style={{ ...MUTED, borderTop: '1px solid var(--wz-border)' }}>
          {t('thread.turn')}
        </p>
      );
  }
});

/** How it ended, from the run's own record: a harness's last line is not always its end. */
function End({ run }: { run: Run }) {
  if (run.ended_at == null || !run.outcome) return null;
  const mark = run.outcome === 'succeeded' ? 'check' : run.outcome === 'failed' ? 'cross' : 'square';
  const said = {
    outcome: t(`run.outcome.${run.outcome}`),
    time: formatShortTime(run.ended_at),
  };
  return (
    <p className="font-medium" style={{ color: 'var(--wz-text)' }} data-thread-end={run.outcome}>
      <StateMark shape={mark} />
      {run.cause
        ? t('thread.endCause', { ...said, cause: t(`cause.${run.cause}`) })
        : t('thread.end', said)}
    </p>
  );
}

function Raw({ run }: { run: Run }) {
  const { data: lines, isLoading } = useRunLog(run.id, RAW_LINES);
  if (isLoading) return <p style={MUTED}>{t('panel.loading')}</p>;
  if (!lines || lines.length === 0) return <p style={MUTED}>{t('run.emptyLog')}</p>;
  return (
    <>
      <p style={MUTED}>{t('thread.rawHint', { count: RAW_LINES, run: run.id })}</p>
      <pre
        className="max-h-96 overflow-auto p-2 font-mono text-xs"
        style={{
          backgroundColor: 'var(--wz-bg)',
          border: '1px solid var(--wz-border)',
          borderRadius: 'var(--wz-radius-sm)',
          color: 'var(--wz-text)',
        }}
      >
        {lines.map(visible).join('\n')}
      </pre>
    </>
  );
}

function Told({ run }: { run: Run }) {
  const active = run.ended_at == null;
  const { data, isError } = useRunTranscript(run.id, active);
  const frame = useRef<HTMLDivElement>(null);
  // A run at work is read at its end, and stays there until the reader moves up.
  const following = useRef(active);
  useLayoutEffect(() => {
    if (following.current && frame.current) frame.current.scrollTop = frame.current.scrollHeight;
  }, [data]);
  if (isError) return <p style={MUTED}>{t('thread.unread')}</p>;
  if (!data) return <p style={MUTED}>{t('panel.loading')}</p>;
  return (
    <div
      ref={frame}
      role="group"
      aria-label={t('thread.title')}
      // Reached by the keyboard, to be scrolled by it.
      tabIndex={0}
      onScroll={(e) => {
        const { scrollTop, scrollHeight, clientHeight } = e.currentTarget;
        following.current = active && scrollHeight - scrollTop - clientHeight < 24;
      }}
      className="flex min-w-0 flex-col gap-2 overflow-auto p-2"
      style={{
        maxHeight: '32rem',
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-sm)',
      }}
    >
      {data.earlier > 0 ? <p style={MUTED}>{t('thread.earlier', { count: data.earlier })}</p> : null}
      {data.entries.length === 0 ? <p style={MUTED}>{t('run.emptyLog')}</p> : null}
      {data.entries.map((entry, index) => (
        <Line key={data.earlier + index} entry={entry} active={active} />
      ))}
      {data.touched.length > 0 ? (
        <p style={{ ...MUTED, overflowWrap: 'anywhere' }}>
          {t('thread.touched', { files: data.touched.map(visible).join(', ') })}
        </p>
      ) : null}
      <End run={run} />
    </div>
  );
}

/** What a run did, as a thread anybody reads, whatever its harness; the harness's own lines are one click away. */
export function Thread({ run }: { run: Run }) {
  const [raw, setRaw] = useState(false);
  return (
    <div data-thread={run.id} className="mt-1 flex min-w-0 flex-col gap-1.5">
      {raw ? <Raw run={run} /> : <Told run={run} />}
      <button
        type="button"
        onClick={() => setRaw((is) => !is)}
        className="cursor-pointer self-start underline"
        style={{ color: 'var(--wz-accent)' }}
      >
        {t(raw ? 'thread.showTold' : 'thread.showRaw')}
      </button>
    </div>
  );
}
