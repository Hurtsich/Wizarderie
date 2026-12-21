import { t } from '../../i18n';

export function PerformanceView() {
  return (
    <section data-settings-tab="performance">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.performance')}
      </h3>
    </section>
  );
}
