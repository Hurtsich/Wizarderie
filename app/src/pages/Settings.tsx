import { useParams } from 'react-router';
import { useIncidents } from '../api/hooks';
import type { Actor } from '../api/types';
import { Configuration } from '../components/settings/Configuration';
import { ConsumptionView } from '../components/settings/ConsumptionView';
import { DiagnosticList } from '../components/settings/DiagnosticList';
import { General } from '../components/settings/General';
import { Harnesses } from '../components/settings/Harnesses';
import { Incidents } from '../components/settings/Incidents';
import { PerformanceView } from '../components/settings/PerformanceView';
import { Roles } from '../components/settings/Roles';
import { SettingsTabs, tabFromSegment, type SettingsTabId } from '../components/settings/SettingsTabs';
import { Timeline } from '../components/settings/Timeline';
import { t } from '../i18n';

function renderTab(tab: SettingsTabId, canEdit: boolean, onSwitchToken: () => void) {
  switch (tab) {
    case 'general':
      return <General canEdit={canEdit} onSwitchToken={onSwitchToken} />;
    case 'harnesses':
      return <Harnesses canEdit={canEdit} />;
    case 'roles':
      return <Roles canEdit={canEdit} />;
    case 'configuration':
      return <Configuration />;
    case 'incidents':
      return <Incidents canEdit={canEdit} />;
    case 'diagnostic':
      return <DiagnosticList />;
    case 'consumption':
      return <ConsumptionView />;
    case 'performance':
      return <PerformanceView />;
    case 'timeline':
      return <Timeline />;
  }
}

export function Settings({ actor, onSwitchToken }: { actor: Actor; onSwitchToken: () => void }) {
  const { tab } = useParams<{ tab?: string }>();
  const activeTab = tabFromSegment(tab);
  const canEdit = actor.type === 'human';
  const canReadOps = canEdit || actor.type === 'lead';
  const incidents = useIncidents(canReadOps);
  const incidentCount = incidents.data?.open?.length ?? 0;

  return (
    <main data-page="settings" className="mx-auto flex w-full max-w-6xl flex-col gap-4 p-4 sm:p-6">
      <h2 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('nav.settings')}
      </h2>
      <SettingsTabs activeTab={activeTab} incidentCount={incidentCount} />
      <div
        id="settings-tabpanel"
        role="tabpanel"
        aria-labelledby={`settings-tab-${activeTab}`}
      >
        {renderTab(activeTab, canEdit, onSwitchToken)}
      </div>
    </main>
  );
}
