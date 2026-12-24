import { useState } from 'react';
import { useCardChanges, useCardFileLines } from '../../api/hooks';
import type { Actor, ChangedFile, ChangeSet, FileLines as Lines } from '../../api/types';
import { t } from '../../i18n';
import { visible } from '../../lib/visible';
import { formatShortTime } from '../CardTile';
import { FoldMark } from '../FoldMark';
import { FileLines } from './FileLines';

const FIRST_COMMITS = 5;
const FIRST_FILES = 10;
const MUTED = { color: 'var(--wz-text-muted)' };

function Sentence({ children }: { children: string }) {
  return (
    <p className="text-xs" style={{ ...MUTED, overflowWrap: 'anywhere' }}>
      {children}
    </p>
  );
}

function ShowAll({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="cursor-pointer self-start text-xs underline"
      style={{ color: 'var(--wz-accent)' }}
    >
      {label}
    </button>
  );
}

const signed = (sign: string, count: number) => sign + count;

/** `+12 −3`: a number, a sign and a colour, and the words for who hears the page. */
function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="shrink-0 font-mono text-xs">
      <span className="sr-only">{t('changes.counts', { added, removed })}</span>
      <span aria-hidden="true" style={{ color: added > 0 ? 'var(--wz-success)' : 'var(--wz-text-muted)' }}>
        {signed('+', added)}
      </span>{' '}
      <span aria-hidden="true" style={{ color: removed > 0 ? 'var(--wz-danger)' : 'var(--wz-text-muted)' }}>
        {signed('−', removed)}
      </span>
    </span>
  );
}

function OpenedFile({ card, set, file }: { card: number; set: ChangeSet; file: ChangedFile }) {
  const { data, isError } = useCardFileLines(card, set, file);
  const said = (lines: Lines | undefined): string | null => {
    if (isError) return t('changes.file.unread');
    if (!lines) return t('panel.loading');
    return lines.state === 'lines' ? null : t(`changes.file.${lines.state}`);
  };
  const sentence = said(data);
  if (sentence !== null || data?.state !== 'lines') {
    return (
      <div className="px-2 py-1.5">
        <Sentence>{sentence ?? ''}</Sentence>
      </div>
    );
  }
  return (
    <>
      <FileLines hunks={data.hunks} />
      {data.cut ? (
        <div className="px-2 py-1.5">
          <Sentence>{t('changes.file.cut', { command: gitDiff(set) })}</Sentence>
        </div>
      ) : null}
    </>
  );
}

/** The command that tells the rest. Without the file's name: it may hold anything, and this is meant to be pasted. */
function gitDiff(set: ChangeSet): string {
  return `git diff ${set.base.slice(0, 10)} ${set.head.slice(0, 10)}`;
}

function File({ card, set, file }: { card: number; set: ChangeSet; file: ChangedFile }) {
  const [open, setOpen] = useState(false);
  const [added, removed] = [file.added, file.removed];
  return (
    <li data-file={file.kind} style={{ borderTop: '1px solid var(--wz-border)' }}>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((is) => !is)}
        className="flex w-full cursor-pointer items-baseline gap-2 px-2 py-1.5 text-left text-xs"
        style={{ color: 'var(--wz-text)' }}
      >
        <FoldMark open={open} />
        <span className="min-w-0 flex-1 font-mono" style={{ overflowWrap: 'anywhere' }}>
          {[file.from, file.path].flatMap((name) => (name ? [visible(name)] : [])).join(' → ')}
        </span>
        {file.kind === 'modified' ? null : (
          <span className="shrink-0" style={MUTED}>
            {t(`changes.kind.${file.kind}`)}
          </span>
        )}
        {added == null || removed == null ? (
          <span className="shrink-0" style={MUTED}>
            {t('changes.binary')}
          </span>
        ) : (
          <Counts added={added} removed={removed} />
        )}
      </button>
      {open ? (
        <div style={{ borderTop: '1px solid var(--wz-border)' }}>
          <OpenedFile card={card} set={set} file={file} />
        </div>
      ) : null}
    </li>
  );
}

function Commits({ set }: { set: ChangeSet }) {
  const [all, setAll] = useState(false);
  // The last ones say where the work is.
  const shown = all ? set.commits : set.commits.slice(-FIRST_COMMITS);
  const untold = set.commit_count - set.commits.length;
  return (
    <div className="flex flex-col gap-1">
      <ol className="flex flex-col gap-0.5" aria-label={t('changes.commits')}>
        {shown.map((commit) => (
          <li key={commit.sha} className="flex items-baseline gap-2 text-xs">
            <span className="shrink-0 font-mono" style={MUTED}>
              {commit.sha.slice(0, 7)}
            </span>
            <span className="min-w-0 flex-1" style={{ overflowWrap: 'anywhere' }}>
              {visible(commit.subject)}
            </span>
            <span className="shrink-0" style={MUTED} title={visible(commit.author)}>
              {formatShortTime(commit.at)}
            </span>
          </li>
        ))}
      </ol>
      {shown.length < set.commits.length ? (
        <ShowAll
          label={t('changes.allCommits', { count: set.commits.length })}
          onClick={() => setAll(true)}
        />
      ) : null}
      {untold > 0 ? <Sentence>{t('changes.olderCommits', { count: untold })}</Sentence> : null}
    </div>
  );
}

function Files({ card, set }: { card: number; set: ChangeSet }) {
  const [all, setAll] = useState(false);
  const shown = all ? set.files : set.files.slice(0, FIRST_FILES);
  const untold = set.file_count - set.files.length;
  return (
    <div className="flex flex-col gap-1">
      <ul
        aria-label={t('changes.files')}
        className="overflow-hidden"
        style={{
          border: '1px solid var(--wz-border)',
          borderTop: 'none',
          borderRadius: 'var(--wz-radius)',
          backgroundColor: 'var(--wz-surface)',
        }}
      >
        {shown.map((file) => (
          <File key={file.path} card={card} set={set} file={file} />
        ))}
      </ul>
      {shown.length < set.files.length ? (
        <ShowAll label={t('changes.allFiles', { count: set.files.length })} onClick={() => setAll(true)} />
      ) : null}
      {untold > 0 ? (
        <Sentence>{t('changes.untoldFiles', { count: untold, command: `${gitDiff(set)} --stat` })}</Sentence>
      ) : null}
    </div>
  );
}

/** `one` or `many`: the two languages count nothing as one of them and not of the other. */
function counted(key: string, count: number): string {
  return t(count === 1 ? `${key}.one` : `${key}.many`, { count });
}

function Told({ card, set }: { card: number; set: ChangeSet }) {
  if (set.commit_count === 0) return <Sentence>{t('changes.noCommit')}</Sentence>;
  return (
    <>
      <p className="flex flex-wrap items-baseline gap-x-2 text-xs">
        <span>{counted('changes.commitCount', set.commit_count)}</span>
        <span>{counted('changes.fileCount', set.file_count)}</span>
        <Counts added={set.added} removed={set.removed} />
      </p>
      <Commits set={set} />
      {set.files.length > 0 ? (
        <Files card={card} set={set} />
      ) : (
        <Sentence>{t('changes.noFile')}</Sentence>
      )}
    </>
  );
}

/**
 * What a card changes in its repository: its commits, its files and, one file at a time, its lines. Only the user
 * and the lead may read it, and a card no run worked on shows nothing. Everything here was written by an agent: it
 * is drawn as text, never as HTML.
 */
export function Changes({ card, actor, working }: { card: number; actor: Actor; working: boolean }) {
  const mayRead = actor.type === 'human' || actor.type === 'lead';
  const { data, isError } = useCardChanges(mayRead ? card : null, working);
  if (!mayRead || (!data && !isError) || data?.state === 'none') return null;
  return (
    <section data-block="changes" className="flex min-w-0 flex-col gap-2">
      <h3 className="text-xs font-semibold uppercase" style={MUTED}>
        {t('changes.title')}
      </h3>
      {!data ? <Sentence>{t('changes.unread')}</Sentence> : null}
      {data?.state === 'nothing' ? <Sentence>{t('changes.nothing')}</Sentence> : null}
      {data?.state === 'gone' ? (
        <Sentence>{t('changes.gone', { branch: data.branch })}</Sentence>
      ) : null}
      {data?.state === 'unreadable' ? (
        <Sentence>{t('changes.unreadable', { detail: visible(data.detail) })}</Sentence>
      ) : null}
      {data?.state === 'branch' || data?.state === 'merged' ? (
        <>
          <Sentence>
            {data.state === 'merged'
              ? t(data.last_only ? 'changes.mergedLast' : 'changes.merged')
              : t(working ? 'changes.branchWorking' : 'changes.branch', { branch: `card/${card}` })}
          </Sentence>
          <Told card={card} set={data} />
        </>
      ) : null}
    </section>
  );
}
