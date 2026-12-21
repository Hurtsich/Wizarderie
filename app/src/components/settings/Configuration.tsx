import { t } from '../../i18n';

export function Configuration() {
  return (
    <section data-settings-tab="configuration">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.configuration')}
      </h3>
    </section>
  );
}
