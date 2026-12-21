import { t } from '../../i18n';

export function Incidents() {
  return (
    <section data-settings-tab="incidents">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.incidents')}
      </h3>
    </section>
  );
}
