import { useState, type FormEvent } from 'react';
import type { Actor, Run } from '../api/types';
import { t } from '../i18n';
import { formatShortTime } from './CardTile';
import { LiveLine } from './run/LiveLine';
import { RunUsage } from './run/RunUsage';
import { Thread } from './run/Thread';
import { StateMark } from './StateMark';

interface RunListProps {
  runs: Run[];
  actor: Actor;
  onStopRun: (runId: number) => Promise<void>;
  onMessageRun: (runId: number, text: string) => Promise<void>;
}

export function RunList({ runs, actor, onStopRun, onMessageRun }: RunListProps) {
  const [messageByRun, setMessageByRun] = useState<Record<number, string>>({});
  const [logRunId, setLogRunId] = useState<number | null>(null);
  const canControl = actor.type === 'human' || actor.type === 'lead';

  if (runs.length === 0) {
    return (
      <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
        {t('run.none')}
      </p>
    );
  }

  const handleMessageSubmit = async (e: FormEvent, runId: number) => {
    e.preventDefault();
    const text = (messageByRun[runId] ?? '').trim();
    if (!text) return;
    await onMessageRun(runId, text);
    setMessageByRun((prev) => ({ ...prev, [runId]: '' }));
  };

  return (
    <ul className="flex flex-col gap-2">
      {runs.map((run) => {
        const active = run.ended_at == null;
        const actorName = run.role
          ? run.instance != null
            ? `${run.role}-${run.instance}`
            : run.role
          : t(`run.kind.${run.kind}`);
        const outcomeStyle =
          run.outcome === 'succeeded'
            ? { bg: 'var(--wz-success-soft)', fg: 'var(--wz-success)' }
            : run.outcome === 'failed'
              ? { bg: 'var(--wz-danger-soft)', fg: 'var(--wz-danger)' }
              : { bg: 'var(--wz-warning-soft)', fg: 'var(--wz-warning)' };

        return (
          <li
            key={run.id}
            data-run-id={run.id}
            className="flex flex-col gap-1.5 p-2.5 text-xs"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="font-mono font-semibold" style={{ color: 'var(--wz-text)' }}>
                  {t('card.idPrefix', { id: run.id })}
                </span>
                <span className="font-medium" style={{ color: 'var(--wz-text)' }}>
                  {actorName}
                </span>
                {run.harness ? (
                  <span style={{ color: 'var(--wz-text-muted)' }}>{run.harness}</span>
                ) : null}
                {active ? (
                  <span
                    className="px-1.5 py-0.5 font-medium"
                    style={{
                      backgroundColor: 'var(--wz-info-soft)',
                      color: 'var(--wz-info)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    <StateMark shape="circle" />
                    {t('run.active')}
                  </span>
                ) : run.outcome ? (
                  <span
                    className="px-1.5 py-0.5 font-medium"
                    style={{
                      backgroundColor: outcomeStyle.bg,
                      color: outcomeStyle.fg,
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    <StateMark
                      shape={run.outcome === 'succeeded' ? 'check' : run.outcome === 'failed' ? 'cross' : 'square'}
                    />
                    {t(`run.outcome.${run.outcome}`)}
                  </span>
                ) : null}
                {run.cause ? (
                  <span style={{ color: 'var(--wz-text-muted)' }}>
                    {t('run.cause', { cause: t(`cause.${run.cause}`) })}
                  </span>
                ) : null}
              </div>

              <div className="flex items-center gap-2" style={{ color: 'var(--wz-text-muted)' }}>
                <span>{t('run.startedAt', { time: formatShortTime(run.started_at) })}</span>
                {run.ended_at != null ? (
                  <span>{t('run.endedAt', { time: formatShortTime(run.ended_at) })}</span>
                ) : null}
              </div>
            </div>

            {active ? <LiveLine run={run.id} kind={run.kind} /> : null}

            {run.verify ? (
              <div data-run-verify className="flex flex-col gap-0.5">
                <span style={{ overflowWrap: 'anywhere' }}>
                  {t('run.verify.command', { command: run.verify.command })}
                </span>
                <span>
                  {run.verify.exit_code != null
                    ? t('run.verify.exit', { code: run.verify.exit_code })
                    : t('run.verify.noExitCode')}
                </span>
                <span>{t('run.verify.output')}</span>
                {run.verify.output ? (
                  <pre
                    className="max-h-48 overflow-auto p-2 font-mono"
                    style={{
                      backgroundColor: 'var(--wz-bg)',
                      border: '1px solid var(--wz-border)',
                      borderRadius: 'var(--wz-radius-sm)',
                      color: 'var(--wz-text)',
                      overflowWrap: 'anywhere',
                    }}
                  >
                    {run.verify.output}
                  </pre>
                ) : (
                  <span style={{ color: 'var(--wz-text-muted)' }}>{t('run.verify.noOutput')}</span>
                )}
              </div>
            ) : run.note ? (
              <p
                className="whitespace-pre-wrap"
                style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}
              >
                {run.note}
              </p>
            ) : null}

            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="min-w-0" style={{ color: 'var(--wz-text-muted)' }}>
                <RunUsage run={run} />
              </div>

              {canControl ? (
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setLogRunId((cur) => (cur === run.id ? null : run.id))}
                    className="cursor-pointer underline"
                    style={{ color: 'var(--wz-accent)' }}
                  >
                    {logRunId === run.id ? t('run.hideLog') : t('run.showLog')}
                  </button>
                  {active ? (
                    <button
                      type="button"
                      onClick={() => void onStopRun(run.id)}
                      className="cursor-pointer px-2 py-0.5 font-medium"
                      style={{
                        backgroundColor: 'var(--wz-danger-soft)',
                        color: 'var(--wz-danger)',
                        borderRadius: 'var(--wz-radius-sm)',
                      }}
                    >
                      {t('run.stop')}
                    </button>
                  ) : null}
                </div>
              ) : null}
            </div>

            {active && canControl ? (
              <form
                onSubmit={(e) => void handleMessageSubmit(e, run.id)}
                className="mt-1 flex gap-1.5"
              >
                <input
                  type="text"
                  value={messageByRun[run.id] ?? ''}
                  onChange={(e) =>
                    setMessageByRun((prev) => ({ ...prev, [run.id]: e.target.value }))
                  }
                  placeholder={t('run.messagePlaceholder')}
                  className="min-w-0 flex-1 px-2 py-1 text-xs"
                  style={{
                    backgroundColor: 'var(--wz-surface)',
                    color: 'var(--wz-text)',
                    border: '1px solid var(--wz-border)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                />
                <button
                  type="submit"
                  className="cursor-pointer px-2 py-1 font-medium"
                  style={{
                    backgroundColor: 'var(--wz-accent)',
                    color: 'var(--wz-text-inverse)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  {t('run.sendMessage')}
                </button>
              </form>
            ) : null}

            {logRunId === run.id && canControl ? <Thread run={run} /> : null}
          </li>
        );
      })}
    </ul>
  );
}
