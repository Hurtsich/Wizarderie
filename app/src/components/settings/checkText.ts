import type { Check } from '../../api/types';
import { getLocale, t } from '../../i18n';
import { harnessText } from '../harnessText';

/** Whether a count takes the singular: at 1 in English, at 0 and 1 in French (as DayBars says it). */
function singular(value: number): boolean {
  return getLocale() === 'fr' ? value <= 1 : value === 1;
}

/** A count of bytes with its word, said as the page's language says a byte count. */
function bytes(value: number): string {
  return t(singular(value) ? 'ops.diagnostic.note.byteOne' : 'ops.diagnostic.note.byteMany', { value });
}

/**
 * The detail of a check in the page's language: the note's data when the page has words for it, the
 * server's own sentence when it has none — a value, the machine's words, or a note it does not know.
 */
export function checkText(check: Check): string {
  if (!check.note) return check.detail;
  switch (check.note.code) {
    case 'server':
      return t('ops.diagnostic.note.server', {
        version: check.note.version,
        schema: check.note.schema,
        secs: check.note.running_secs,
      });
    case 'database':
      return t('ops.diagnostic.note.database', {
        db: bytes(check.note.db_bytes),
        wal: bytes(check.note.wal_bytes),
      });
    case 'backup':
      return check.note.hours == null
        ? t('ops.diagnostic.note.noBackup')
        : t('ops.diagnostic.note.backup', { hours: check.note.hours });
    case 'no_tick':
      return t('ops.diagnostic.note.noTick', { secs: check.note.secs });
    case 'dispatcher_paused':
      return t('ops.diagnostic.note.dispatcherPaused');
    case 'dispatcher_running':
      return t('ops.diagnostic.note.dispatcherRunning');
    case 'git_silent':
      return t('ops.diagnostic.note.gitSilent');
    case 'skills':
      return check.note.look_at.length === 0
        ? t(
            singular(check.note.installed)
              ? 'ops.diagnostic.note.skillsOne'
              : 'ops.diagnostic.note.skillsMany',
            { count: check.note.installed },
          )
        : t('ops.diagnostic.note.skillsToLook', { list: check.note.look_at.join(', ') });
    case 'lead':
      if (!check.note.present) return t('ops.diagnostic.note.leadAbsent');
      return check.note.watching
        ? t('ops.diagnostic.note.leadWatching')
        : t('ops.diagnostic.note.leadNotWatching');
    case 'sandbox_failure':
      return t('ops.diagnostic.note.sandboxFailure', { detail: check.detail });
    case 'harness':
      return harnessText(check.note.reason, check.detail);
    default:
      return check.detail;
  }
}
