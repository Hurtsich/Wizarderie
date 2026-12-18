import { useState } from 'react';
import { useNavigate } from 'react-router';
import type { SetupState, SetupStep } from '../../api/types';
import { t } from '../../i18n';
import { StateMark } from '../StateMark';

const KNOWN_STEPS = new Set(['sandbox', 'git', 'lead', 'agents', 'roles', 'project']);

function stepLabel(id: string): string {
  return KNOWN_STEPS.has(id) ? t(`setup.step.${id}`) : id;
}

/** Ordered list of installation steps: done steps show a mark; undone steps show detail and a copyable fix. */
export function SetupStepList({ steps }: { steps: SetupStep[] }) {
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const handleCopy = async (id: string, command: string) => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopiedId(id);
    } catch {
      // Clipboard may be unavailable in headless or restricted contexts.
    }
  };

  return (
    <ul className="flex flex-col gap-2">
      {steps.map((step) => (
        <li
          key={step.id}
          data-setup-step={step.id}
          data-setup-done={step.done ? 'true' : 'false'}
          className="flex min-w-0 flex-col gap-1 py-1"
          style={{ borderBottom: '1px solid var(--wz-border)' }}
        >
          <div className="flex flex-wrap items-center gap-2">
            <span
              className="inline-flex items-center px-1.5 py-0.5 text-xs font-medium"
              style={{
                backgroundColor: step.done ? 'var(--wz-success-soft)' : 'var(--wz-danger-soft)',
                color: step.done ? 'var(--wz-success)' : 'var(--wz-danger)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            >
              <StateMark shape={step.done ? 'check' : 'cross'} />
              {step.done ? t('setup.done') : t('setup.pending')}
            </span>
            <span className="text-base font-medium" style={{ color: 'var(--wz-text)' }}>
              {stepLabel(step.id)}
            </span>
          </div>
          {!step.done && (
            <div className="flex min-w-0 flex-col gap-1.5 pl-1">
              {step.detail ? (
                <p className="break-words text-sm" style={{ color: 'var(--wz-text-muted)' }}>
                  {step.detail}
                </p>
              ) : null}
              {step.fix ? (
                <div className="flex flex-wrap items-center gap-2">
                  <code
                    className="break-all px-2 py-1 font-mono text-xs"
                    style={{
                      backgroundColor: 'var(--wz-surface-muted)',
                      color: 'var(--wz-text)',
                      border: '1px solid var(--wz-border)',
                      borderRadius: 'var(--wz-radius)',
                    }}
                  >
                    {step.fix}
                  </code>
                  <button
                    type="button"
                    aria-label={t('setup.copyCommand', { command: step.fix })}
                    onClick={() => void handleCopy(step.id, step.fix)}
                    className="cursor-pointer px-2 py-1 text-xs font-medium"
                    style={{
                      backgroundColor: 'var(--wz-surface-muted)',
                      color: 'var(--wz-text)',
                      border: '1px solid var(--wz-border)',
                      borderRadius: 'var(--wz-radius)',
                    }}
                  >
                    {copiedId === step.id ? t('setup.copied') : t('setup.copy')}
                  </button>
                </div>
              ) : null}
            </div>
          )}
        </li>
      ))}
    </ul>
  );
}

/** First block on the home page while the installation is incomplete. */
export function SetupBlock({ state, inShell }: { state: SetupState; inShell: boolean }) {
  const navigate = useNavigate();

  return (
    <section
      data-block="setup"
      aria-label={t('setup.title')}
      className="flex flex-col gap-3 p-4"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border-strong)',
        borderRadius: 'var(--wz-radius-lg)',
        boxShadow: 'var(--wz-shadow-md)',
      }}
    >
      <h3 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text)' }}>
        {t('setup.title')}
      </h3>
      <SetupStepList steps={state.steps} />
      <div>
        {inShell ? (
          <button
            type="button"
            onClick={() => void navigate('/lead')}
            className="cursor-pointer px-3 py-1.5 text-sm font-semibold"
            style={{
              backgroundColor: 'var(--wz-accent)',
              color: 'var(--wz-text-inverse)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            {t('setup.openAssistant')}
          </button>
        ) : (
          <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('setup.runInTerminal')}
          </p>
        )}
      </div>
    </section>
  );
}
