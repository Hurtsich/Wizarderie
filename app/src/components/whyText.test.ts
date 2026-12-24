import fs from 'node:fs';
import path from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import type { Why } from '../api/types';
import { setLocale } from '../i18n';
import en from '../i18n/en.json';
import { whyText } from './whyText';

afterEach(() => setLocale('en'));

describe('whyText', () => {
  it('writes a running card in French from the code and its values', () => {
    setLocale('fr');
    const why: Why = { code: 'running', run: 12, kind: 'work', who: 'worker-1', since: 1_700_000_000_000 };
    const text = whyText(why, 'Is worked on by worker-1 since 2023 (run 12).');
    expect(text).toMatch(/^Est travaillée par worker-1 depuis le .+ \(exécution 12\)\.$/);
    expect(text).not.toContain('Is worked');
  });

  it('writes the frozen card with what it waits for', () => {
    const why: Why = { code: 'frozen', by: 'lead', reason: ' Waiting\n on the review. ', until_cards: [5, 6], until_request: 3 };
    expect(whyText(why, 'x')).toBe('Is frozen by the lead (until cards 5, 6 and request 3): Waiting on the review.');
    setLocale('fr');
    expect(whyText(why, 'x')).toBe('Est gelée par le lead (jusqu’aux cartes 5, 6 et à la demande 3) : Waiting on the review.');
  });

  it('says one card in the singular and names the reserved actors', () => {
    const why: Why = { code: 'frozen', by: 'user', reason: 'Stop', until_cards: [5], until_request: null };
    setLocale('fr');
    expect(whyText(why, 'x')).toBe('Est gelée par l’utilisateur (jusqu’à la carte 5) : Stop.');
    expect(whyText(why, 'x', { type: 'human' })).toBe('Est gelée par vous (jusqu’à la carte 5) : Stop.');
  });

  it('adds no full stop to a reason that already ends its sentence', () => {
    for (const reason of ['What now?', 'Stop!', 'Later…']) {
      const why: Why = { code: 'frozen', by: 'lead', reason, until_cards: [], until_request: null };
      expect(whyText(why, 'x')).toBe(`Is frozen by the lead: ${reason}`);
      setLocale('fr');
      expect(whyText(why, 'x')).toBe(`Est gelée par le lead : ${reason}`);
      setLocale('en');
    }
  });

  const causes = (): string[] => {
    const file = path.resolve(import.meta.dirname, '../../../openapi.json');
    const api = JSON.parse(fs.readFileSync(file, 'utf8')) as { components: { schemas: { EndCause: { enum: string[] } } } };
    return api.components.schemas.EndCause.enum;
  };
  const retried = (after: string) => whyText({ code: 'retry_scheduled', at: 1_700_000_000_000, after } as Why, 'x');
  const suspended = (cause: string) =>
    whyText({ code: 'harness_suspended', harness: 'h', since: 1_700_000_000_000, cause, next_trial_at: 1_700_000_060_000 } as Why, 'x');

  it('elides « parce que » before a cause that opens on a vowel', () => {
    setLocale('fr');
    for (const write of [retried, suspended]) {
      expect(write('timeout')).toContain('parce qu’il a dépassé sa durée maximale');
      expect(write('blocked')).toContain('parce qu’un outil nécessaire lui a été refusé');
      expect(write('harness_limit')).toContain('parce que le harnais a atteint sa limite d’usage');
      expect(causes().filter((cause) => /parce que [aeiou]|parce qu’[^aeiou]/.test(write(cause)))).toEqual([]);
    }
  });

  it('keeps « because » as it is in English', () => {
    for (const write of [retried, suspended]) {
      expect(write('timeout')).toContain('because it went past its time limit');
      expect(write('harness_limit')).toContain('because the harness reached its usage limit');
    }
  });

  it('falls back on the server sentence for a code it does not know', () => {
    const why = { code: 'from_the_future' } as unknown as Why;
    expect(whyText(why, 'The server says so.')).toBe('The server says so.');
  });

  it('names the pull request a card waits for, and what is in the way', () => {
    const url = 'https://forge.invalid/pull/1';
    expect(whyText({ code: 'awaiting_pull_request', url, detail: null }, 'x')).toContain(url);
    expect(whyText({ code: 'awaiting_pull_request', url, detail: 'in conflict.' }, 'x')).toMatch(/\(in conflict\)\.$/);
    setLocale('fr');
    expect(
      whyText(
        {
          code: 'awaiting_pull_request',
          url,
          detail: 'it is in conflict with the main branch: resolve it on the forge, or close it',
          reason: { code: 'conflict' },
        },
        'x',
      ),
    ).toContain('elle est en conflit avec la branche principale');
    // An unknown reason code from a newer engine falls back to `detail` without crashing.
    expect(
      whyText(
        {
          code: 'awaiting_pull_request',
          url,
          detail: 'fallback detail',
          reason: { code: 'from_the_future' } as unknown as NonNullable<
            Extract<Why, { code: 'awaiting_pull_request' }>['reason']
          >,
        },
        'x',
      ),
    ).toContain('(fallback detail).');
  });

  it('has a text for every pull request reason the API can send', () => {
    const file = path.resolve(import.meta.dirname, '../../../openapi.json');
    const api = JSON.parse(fs.readFileSync(file, 'utf8')) as {
      components: {
        schemas: { PullRequestReason: { oneOf: { properties: { code: { enum: string[] } } }[] } };
      };
    };
    const codes = api.components.schemas.PullRequestReason.oneOf.map((v) => v.properties.code.enum[0]);
    expect(codes.length).toBeGreaterThan(0);
    for (const locale of ['en', 'fr'] as const) {
      setLocale(locale);
      const url = 'https://forge.invalid/pull/1';
      for (const code of codes) {
        const text = whyText(
          {
            code: 'awaiting_pull_request',
            url,
            detail: 'd',
            reason: { code, detail: 'd', files: ['a.rs'], remote: 'origin', base: 'main' } as unknown as NonNullable<
              Extract<Why, { code: 'awaiting_pull_request' }>['reason']
            >,
          },
          'fallback',
        );
        expect(text, `${locale} ${code}`).not.toContain(`why.pr.${code}`);
        expect(text, `${locale} ${code}`).toContain(url);
      }
    }
  });

  it('has a text for every code the API can send', () => {
    const file = path.resolve(import.meta.dirname, '../../../openapi.json');
    const api = JSON.parse(fs.readFileSync(file, 'utf8')) as {
      components: { schemas: { Why: { oneOf: { properties: { code: { enum: string[] } } }[] } } };
    };
    const codes = api.components.schemas.Why.oneOf.map((v) => v.properties.code.enum[0]);
    const keys = Object.keys(en);
    const missing = codes.filter((code) => !keys.some((k) => k.startsWith(`why.text.${code}`)));
    expect(missing).toEqual([]);
  });
});

describe('the name of an actor in a reason', () => {
  afterEach(() => setLocale('en'));

  it('is_written_bare', () => {
    setLocale('fr');
    for (const code of ['assignee_acts', 'reviewer_acts'] as const) {
      const text = whyText({ code, who: 'user' }, '');
      expect(text).toContain('C’est à Utilisateur de');
      expect(text).not.toContain('`');
    }
  });
});
