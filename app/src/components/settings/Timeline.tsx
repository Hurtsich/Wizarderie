import { t } from '../../i18n';

export function Timeline() {
  return (
    <section data-settings-tab="timeline">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.timeline')}
      </h3>
    </section>
  );
}
