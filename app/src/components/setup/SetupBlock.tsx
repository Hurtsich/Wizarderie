import { useState } from 'react';
import { useNavigate } from 'react-router';
import type { HarnessProblem, SetupState, SetupStep, SetupWhy } from '../../api/types';
import { t } from '../../i18n';
import { harnessText } from '../harnessText';
import { StateMark } from '../StateMark';

const KNOWN_STEPS = new Set(['sandbox', 'git', 'lead', 'agents', 'roles', 'project']);

function stepLabel(id: string): string {
  return KNOWN_STEPS.has(id) ? t(`setup.step.${id}`) : id;
}

const codeStyle = {
  backgroundColor: 'var(--wz-surface-muted)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius)',
};

/** What is missing, one line each, written in the page's language from the server's codes. */
function whyLines(why: SetupWhy): string[] {
  switch (why.code) {
    case 'sandbox':
      return [t('setup.why.sandbox', { detail: why.detail })];
    case 'git':
      return [t('setup.why.git', { detail: why.detail })];
    case 'lead_unavailable':
      return [problemLine(why.problem)];
    case 'lead_unknown':
      return [t('setup.why.lead_unknown', { harness: why.harness })];
    case 'no_agent_harness':
      return why.problems.map(problemLine);
    case 'roles_without_harness':
      return [
        t('setup.why.roles_without_harness', {
          list: why.roles.map((r) => `${r.role} (${r.harness})`).join(', '),
        }),
      ];
    case 'no_project':
      return [t('setup.why.no_project')];
  }
}

function problemLine(problem: HarnessProblem): string {
  return t('setup.why.problem', {
    harness: problem.harness,
    reason: harnessText(problem.reason, problem.detail),
  });
}

/** Ordered list of installation steps: done steps show a mark; undone steps what is missing and what to run. */
export function SetupStepList({ steps }: { steps: SetupStep[] }) {
  const [copied, setCopied] = useState<string | null>(null);

  const handleCopy = async (key: string, command: string) => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopied(key);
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
              {(step.why ? whyLines(step.why) : [step.detail]).map((line) => (
                <p key={line} className="break-words text-sm" style={{ color: 'var(--wz-text-muted)' }}>
                  {line}
                </p>
              ))}
              {step.commands.map((command) => {
                const key = `${step.id} ${command}`;
                return (
                  <div key={command} className="flex flex-wrap items-center gap-2">
                    <code className="break-all px-2 py-1 font-mono text-xs" style={codeStyle}>
                      {command}
                    </code>
                    <button
                      type="button"
                      aria-label={t('setup.copyCommand', { command })}
                      onClick={() => void handleCopy(key, command)}
                      className="cursor-pointer px-2 py-1 text-xs font-medium"
                      style={codeStyle}
                    >
                      {copied === key ? t('setup.copied') : t('setup.copy')}
                    </button>
                  </div>
                );
              })}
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
