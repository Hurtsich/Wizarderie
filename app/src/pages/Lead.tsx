import { useEffect, useState } from 'react';
import { Link } from 'react-router';
import { useSetup } from '../api/hooks';
import { SetupStepList } from '../components/setup/SetupBlock';
import { Terminal } from '../components/Terminal';
import { t } from '../i18n';
import { getShell } from '../shell';

const codeStyle = {
  backgroundColor: 'var(--wz-surface-muted)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius-sm)',
};

/** A command shown as a command, with its copy. */
function CommandWithCopy({ command }: { command: string }) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
    } catch {
      // Clipboard may be unavailable in headless or restricted contexts.
    }
  };

  return (
    <div className="flex flex-wrap items-center gap-2">
      <code className="break-all px-2 py-1 font-mono text-xs" style={codeStyle}>
        {command}
      </code>
      <button
        type="button"
        aria-label={t('setup.copyCommand', { command })}
        onClick={() => void handleCopy()}
        className="cursor-pointer px-2 py-1 text-xs font-medium"
        style={codeStyle}
      >
        {copied ? t('setup.copied') : t('setup.copy')}
      </button>
    </div>
  );
}

export function Lead() {
  const shell = getShell();
  const setup = useSetup(Boolean(shell.lead));
  const [sessionKey, setSessionKey] = useState(0);
  const [sawAssistant, setSawAssistant] = useState(false);
  const [startedLead, setStartedLead] = useState(false);

  const steps = Array.isArray(setup.data?.steps) ? setup.data.steps : [];
  const assistantPending = steps.some(
    (step) => (step.id === 'lead' || step.id === 'project') && !step.done,
  );

  useEffect(() => {
    if (assistantPending) {
      setSawAssistant(true);
      setStartedLead(false);
    }
  }, [assistantPending]);

  if (!shell.lead) {
    return (
      <main className="mx-auto flex w-full max-w-2xl flex-col gap-4 p-6">
        <div
          className="flex flex-col gap-3 p-5"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-lg)',
            boxShadow: 'var(--wz-shadow-sm)',
          }}
        >
          <h2 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
            {t('lead.title')}
          </h2>
          <p className="text-sm leading-relaxed" style={{ color: 'var(--wz-text-muted)' }}>
            {t('lead.desktopOnly')}
          </p>
          <div className="flex flex-col gap-1">
            <span className="text-xs font-medium" style={{ color: 'var(--wz-text)' }}>
              {t('lead.launchDesktop')}
            </span>
            <CommandWithCopy command={t('lead.launchDesktopCommand')} />
            <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {t('lead.launchDesktopNote')}
            </p>
          </div>
          <p className="text-sm leading-relaxed" style={{ color: 'var(--wz-text-muted)' }}>
            {t('lead.withoutDesktop')}
          </p>
          <div className="flex flex-col gap-1">
            <span className="text-xs font-medium" style={{ color: 'var(--wz-text)' }}>
              {t('lead.inTerminal')}
            </span>
            <CommandWithCopy command="wzdr lead start" />
          </div>
          <div>
            <Link
              to="/board"
              className="inline-block px-3 py-1.5 text-sm font-medium"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('lead.backToBoard')}
            </Link>
          </div>
        </div>
      </main>
    );
  }

  const canStartLead = sawAssistant && setup.data?.complete === true && !startedLead;

  const handleStartLead = async () => {
    if (!shell.lead) return;
    setStartedLead(true);
    await shell.lead.stop().catch(() => {});
    setSessionKey((k) => k + 1);
  };

  return (
    <main className="flex min-h-0 flex-1 flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {setup.data ? (assistantPending ? t('setup.title') : t('lead.title')) : '\u00A0'}
        </h2>
        {canStartLead ? (
          <button
            type="button"
            onClick={() => void handleStartLead()}
            className="cursor-pointer px-3 py-1.5 text-sm font-semibold"
            style={{
              backgroundColor: 'var(--wz-accent)',
              color: 'var(--wz-text-inverse)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            {t('setup.startLead')}
          </button>
        ) : null}
      </div>
      <div className="flex min-h-0 flex-1 flex-col gap-3 md:flex-row">
        <div className="flex min-h-0 flex-1 flex-col">
          <Terminal key={sessionKey} lead={shell.lead} />
        </div>
        {assistantPending ? (
          <aside
            data-block="setup-steps"
            aria-label={t('setup.title')}
            className="flex flex-col gap-2 overflow-y-auto p-3 md:w-80 md:shrink-0"
            style={{
              backgroundColor: 'var(--wz-surface)',
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius-lg)',
            }}
          >
            <SetupStepList steps={steps} />
          </aside>
        ) : null}
      </div>
    </main>
  );
}
