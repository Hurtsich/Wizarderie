import { useRef, type KeyboardEvent } from 'react';
import { Link, useNavigate } from 'react-router';
import { t } from '../../i18n';

export type SettingsTabId =
  | 'general'
  | 'harnesses'
  | 'roles'
  | 'configuration'
  | 'incidents'
  | 'diagnostic'
  | 'consumption'
  | 'performance'
  | 'timeline';

export interface SettingsTab {
  id: SettingsTabId;
  path: string;
  labelKey: string;
}

export const SETTINGS_TABS: readonly SettingsTab[] = [
  { id: 'general', path: '/settings', labelKey: 'settings.tabs.general' },
  { id: 'harnesses', path: '/settings/harnesses', labelKey: 'settings.tabs.harnesses' },
  { id: 'roles', path: '/settings/roles', labelKey: 'settings.tabs.roles' },
  { id: 'configuration', path: '/settings/configuration', labelKey: 'settings.tabs.configuration' },
  { id: 'incidents', path: '/settings/incidents', labelKey: 'settings.tabs.incidents' },
  { id: 'diagnostic', path: '/settings/diagnostic', labelKey: 'settings.tabs.diagnostic' },
  { id: 'consumption', path: '/settings/consumption', labelKey: 'settings.tabs.consumption' },
  { id: 'performance', path: '/settings/performance', labelKey: 'settings.tabs.performance' },
  { id: 'timeline', path: '/settings/timeline', labelKey: 'settings.tabs.timeline' },
];

export function tabFromSegment(segment: string | undefined): SettingsTabId {
  if (!segment) return 'general';
  const match = SETTINGS_TABS.find((tab) => tab.id === segment);
  return match ? match.id : 'general';
}

interface SettingsTabsProps {
  activeTab: SettingsTabId;
  incidentCount: number;
}

export function SettingsTabs({ activeTab, incidentCount }: SettingsTabsProps) {
  const navigate = useNavigate();
  const tabRefs = useRef<Array<HTMLAnchorElement | null>>([]);

  const moveTo = (index: number) => {
    const target = SETTINGS_TABS[index];
    if (!target) return;
    tabRefs.current[index]?.focus();
    void navigate(target.path);
  };

  const handleKeyDown = (index: number, e: KeyboardEvent<HTMLAnchorElement>) => {
    let next: number | null = null;
    if (e.key === 'ArrowRight') {
      next = (index + 1) % SETTINGS_TABS.length;
    } else if (e.key === 'ArrowLeft') {
      next = (index - 1 + SETTINGS_TABS.length) % SETTINGS_TABS.length;
    } else if (e.key === 'Home') {
      next = 0;
    } else if (e.key === 'End') {
      next = SETTINGS_TABS.length - 1;
    }
    if (next === null) return;
    e.preventDefault();
    moveTo(next);
  };

  return (
    <div
      role="tablist"
      aria-label={t('settings.tabs.label')}
      className="flex flex-wrap items-center gap-1 border-b pb-2 text-sm"
      style={{ borderColor: 'var(--wz-border)' }}
    >
      {SETTINGS_TABS.map((tab, index) => {
        const isActive = tab.id === activeTab;
        return (
          <Link
            key={tab.id}
            ref={(el) => {
              tabRefs.current[index] = el;
            }}
            to={tab.path}
            role="tab"
            id={`settings-tab-${tab.id}`}
            aria-selected={isActive}
            aria-controls="settings-tabpanel"
            tabIndex={isActive ? 0 : -1}
            onKeyDown={(e) => handleKeyDown(index, e)}
            className="inline-flex items-center gap-1.5 px-2.5 py-1 font-medium"
            style={{
              backgroundColor: isActive ? 'var(--wz-accent-soft)' : 'transparent',
              color: isActive ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <span>{t(tab.labelKey)}</span>
            {tab.id === 'incidents' && incidentCount > 0 ? (
              <span
                className="px-1.5 text-xs font-semibold"
                style={{
                  backgroundColor: 'var(--wz-danger-soft)',
                  color: 'var(--wz-danger)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {incidentCount}
              </span>
            ) : null}
          </Link>
        );
      })}
    </div>
  );
}
