import { afterEach, describe, expect, it } from 'vitest';
import type { Incident, Why } from '../../api/types';
import { setLocale } from '../../i18n';
import { incidentText } from './incidentText';

afterEach(() => {
  setLocale('en');
});

const ALL_KINDS: Incident[] = [
  {
    kind: 'run_failed',
    card: 12,
    run: 34,
    cause: 'no_delivery',
    since: 1_700_000_000_000,
    why: { code: 'already_ran', run: 34, cause: 'no_delivery' },
  },
  {
    kind: 'rework_cap',
    card: 15,
    since: 1_700_000_000_000,
    why: { code: 'rework_cap_reached', rounds: 3 },
  },
  {
    kind: 'project_not_ready',
    why: { code: 'project_not_ready', detail: 'missing main branch' },
    detail: 'missing main branch',
  },
  {
    kind: 'harness_unavailable',
    harness: 'claude-code',
    detail: 'not logged in',
    reason: { code: 'not_signed_in' },
  },
  {
    kind: 'limit_reached',
    harness: 'claude-code',
    since: 1_700_000_000_000,
    until: 1_700_003_600_000,
    cause: 'harness_limit',
    detail: 'rejected',
  },
  {
    kind: 'harness_suspended',
    harness: 'hermes',
    since: 1_700_000_000_000,
    until: 1_700_001_800_000,
    cause: 'harness_auth',
  },
  {
    kind: 'sandbox_unavailable',
    detail: 'bubblewrap failed',
  },
];

describe('incidentText', () => {
  it('t01_words_every_kind_of_8_2_in_both_languages', () => {
    for (const locale of ['en', 'fr'] as const) {
      setLocale(locale);
      for (const inc of ALL_KINDS) {
        const res = incidentText(inc);
        expect(res.title.length).toBeGreaterThan(0);
        expect(res.title).not.toContain('ops.incidents.');
        expect(res.detail.length).toBeGreaterThan(0);
        expect(res.detail).not.toContain('why.text.');
        expect(res.detail).not.toContain('cause.');
      }
      const enOrFr = incidentText(ALL_KINDS[0]);
      if (locale === 'en') {
        expect(enOrFr.title).toBe('Card run failed');
        expect(enOrFr.fix).toBe('wzdr card relaunch 12');
      } else {
        expect(enOrFr.title).toBe("Échec d'exécution d'une carte");
      }
    }
  });

  it('t01_shows_kind_and_detail_when_reason_is_unknown', () => {
    setLocale('en');
    const unknownWhy = { code: 'future_unseen_reason' } as unknown as Why;
    const res = incidentText({
      kind: 'run_failed',
      card: 9,
      detail: 'raw server detail for unknown reason',
      why: unknownWhy,
    });
    expect(res.title).toBe('Card run failed');
    expect(res.detail).toBe('raw server detail for unknown reason');
    expect(res.fix).toBe('wzdr card relaunch 9');
  });

  it('t01_uses_harness_login_for_harness_unavailable_and_doctor_for_sandbox', () => {
    setLocale('en');
    const harnessInc = incidentText(ALL_KINDS[3]);
    expect(harnessInc.fix).toBe('wzdr harness login claude-code');
    const sandboxInc = incidentText(ALL_KINDS[6]);
    expect(sandboxInc.fix).toBe('wzdr doctor');
  });
});
