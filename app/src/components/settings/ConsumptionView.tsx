import { t } from '../../i18n';

export function ConsumptionView() {
  return (
    <section data-settings-tab="consumption">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.consumption')}
      </h3>
    </section>
  );
}
