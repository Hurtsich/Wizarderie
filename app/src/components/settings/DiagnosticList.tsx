import { t } from '../../i18n';

export function DiagnosticList() {
  return (
    <section data-settings-tab="diagnostic">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.diagnostic')}
      </h3>
    </section>
  );
}
