import type { HarnessReason } from '../api/types';
import { t } from '../i18n';

/**
 * Why a harness cannot run, in the page's language; the probe's own words (`detail`) when the cause has no code.
 * The command that settles it is not part of the sentence: the page gives it beside, ready to copy.
 */
export function harnessText(reason: HarnessReason | null | undefined, detail: string): string {
  if (!reason) return detail;
  return reason.code === 'too_old'
    ? t('harness.reason.too_old', { needs: reason.needs })
    : t(`harness.reason.${reason.code}`);
}
