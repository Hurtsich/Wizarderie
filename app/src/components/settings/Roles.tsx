import { t } from '../../i18n';

export function Roles() {
  return (
    <section data-settings-tab="roles">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.roles')}
      </h3>
    </section>
  );
}
