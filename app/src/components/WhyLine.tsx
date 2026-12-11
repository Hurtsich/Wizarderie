import type { WhyResponse } from '../api/types';
import { t, useLocale } from '../i18n';
import { whyText } from './whyText';

interface WhyLineProps {
  why?: WhyResponse | null;
  loading?: boolean;
}

export function WhyLine({ why, loading }: WhyLineProps) {
  useLocale();
  if (loading && !why) {
    return (
      <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
        {t('why.loading')}
      </p>
    );
  }
  if (!why) return null;

  const isWarning =
    why.why.code === 'frozen' ||
    why.why.code === 'harness_unavailable' ||
    why.why.code === 'harness_suspended' ||
    why.why.code === 'sandbox_unavailable' ||
    why.why.code === 'rework_cap_reached' ||
    why.why.code === 'project_not_ready';

  return (
    <div
      data-why-code={why.why.code}
      className="px-2.5 py-1.5 text-xs"
      style={{
        backgroundColor: isWarning ? 'var(--wz-warning-soft)' : 'var(--wz-surface-muted)',
        color: isWarning ? 'var(--wz-warning)' : 'var(--wz-text)',
        borderRadius: 'var(--wz-radius)',
        border: '1px solid var(--wz-border)',
      }}
    >
      {whyText(why.why, why.sentence)}
    </div>
  );
}
