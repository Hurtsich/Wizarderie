import { t } from '../../i18n';

export function General() {
  return (
    <section data-settings-tab="general">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.general')}
      </h3>
    </section>
  );
}
