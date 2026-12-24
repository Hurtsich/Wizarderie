import { api } from '../../api/client';
import type { Deliverable, DeliverableTicket } from '../../api/types';
import { t } from '../../i18n';
import { getShell } from '../../shell';

/**
 * Opens a delivered file in a tab of its own, or downloads it. The address comes with a ticket good
 * once: a new tab sends no header, and the session's cookie alone opens nothing.
 *
 * In a browser the tab is opened during the click, before anything is awaited, or it would be blocked
 * as a popup; it holds no `opener`. The desktop application hands the address to the system's browser.
 */
export async function openDeliverable(file: Pick<Deliverable, 'id' | 'download'>): Promise<void> {
  const shell = getShell();
  let tab: Window | null = null;
  if (!shell.openExternal && !file.download) {
    tab = window.open('about:blank', '_blank');
    if (!tab) throw new Error(t('deliverables.blocked'));
    tab.opener = null;
  }
  try {
    const { url } = await api<DeliverableTicket>('POST', `/api/deliverables/${file.id}/ticket`);
    const address = `${(await shell.serverInfo()).url.replace(/\/$/, '')}${url}`;
    if (shell.openExternal) {
      await shell.openExternal(address);
    } else if (tab) {
      tab.location.replace(address);
    } else {
      // Served as an attachment: the page stays where it is.
      const link = document.createElement('a');
      link.href = address;
      link.click();
    }
  } catch (error) {
    tab?.close();
    throw error;
  }
}
