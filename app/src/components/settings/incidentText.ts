import type { EndCause, Incident } from '../../api/types';
import { dateLocale, t } from '../../i18n';
import { harnessText } from '../harnessText';
import { whyText } from '../whyText';

const LOGIN_SETTLES = new Set(['not_signed_in', 'sign_in_unverified', 'not_configured']);

function formatInstant(ms: number): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return String(ms);
  return date.toLocaleString(dateLocale(), { dateStyle: 'short', timeStyle: 'short' });
}

export function causeText(cause: EndCause | string): string {
  const key = `cause.${cause}`;
  const text = t(key);
  return text === key ? cause : text;
}

function reasonDetail(incident: Incident): string {
  const causeLabel = incident.cause ? causeText(incident.cause) : '';
  const fallback = incident.detail ?? causeLabel;
  if (incident.why) {
    return whyText(incident.why, fallback || incident.why.code);
  }
  if (causeLabel && incident.detail) {
    return `${causeLabel} — ${incident.detail}`;
  }
  return fallback;
}

/** Title, detail and optional CLI fix for an open incident, in the page's language. */
export function incidentText(incident: Incident): { title: string; detail: string; fix?: string } {
  switch (incident.kind) {
    case 'run_failed':
      return {
        title: t('ops.incidents.kind.run_failed'),
        detail: reasonDetail(incident),
        ...(incident.card != null ? { fix: `wzdr card relaunch ${incident.card}` } : {}),
      };
    case 'rework_cap':
      return {
        title: t('ops.incidents.kind.rework_cap'),
        detail: reasonDetail(incident),
        ...(incident.card != null ? { fix: `wzdr card relaunch ${incident.card}` } : {}),
      };
    case 'project_not_ready':
      return {
        title: t('ops.incidents.kind.project_not_ready'),
        detail: reasonDetail(incident),
      };
    case 'harness_unavailable':
      return {
        title: incident.harness
          ? t('ops.incidents.kind.harness_unavailable.named', { harness: incident.harness })
          : t('ops.incidents.kind.harness_unavailable'),
        detail: harnessText(incident.reason, incident.detail ?? ''),
        // Only a missing login is settled by logging in.
        ...(incident.harness && incident.reason && LOGIN_SETTLES.has(incident.reason.code)
          ? { fix: `wzdr harness login ${incident.harness}` }
          : {}),
      };
    case 'limit_reached': {
      const parts: string[] = [];
      if (incident.detail) parts.push(incident.detail);
      if (incident.cause) parts.push(causeText(incident.cause));
      if (incident.until != null) parts.push(t('ops.incidents.until', { at: formatInstant(incident.until) }));
      return {
        title: incident.harness
          ? t('ops.incidents.kind.limit_reached.named', { harness: incident.harness })
          : t('ops.incidents.kind.limit_reached'),
        detail: parts.join(' · '),
        ...(incident.harness && incident.cause
          ? { fix: `wzdr harness resume ${incident.harness}` }
          : {}),
      };
    }
    case 'harness_suspended': {
      const causeLabel = incident.cause ? causeText(incident.cause) : '';
      let detail =
        causeLabel && incident.until != null
          ? t('ops.incidents.suspendedDetail', {
              cause: causeLabel,
              at: formatInstant(incident.until),
            })
          : [causeLabel, incident.until != null ? t('ops.incidents.until', { at: formatInstant(incident.until) }) : '']
              .filter(Boolean)
              .join(' · ');
      if (incident.detail) {
        detail = detail ? `${detail} — ${incident.detail}` : incident.detail;
      }
      return {
        title: incident.harness
          ? t('ops.incidents.kind.harness_suspended.named', { harness: incident.harness })
          : t('ops.incidents.kind.harness_suspended'),
        detail,
        ...(incident.harness ? { fix: `wzdr harness resume ${incident.harness}` } : {}),
      };
    }
    case 'sandbox_unavailable':
      return {
        title: t('ops.incidents.kind.sandbox_unavailable'),
        detail: incident.detail ?? '',
        fix: 'wzdr doctor',
      };
  }
}
