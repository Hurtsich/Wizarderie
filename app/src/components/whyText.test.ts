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
    expect(text).toMatch(/^Est travaillée par worker-1 depuis le .+ \(run 12\)\.$/);
    expect(text).not.toContain('Is worked');
  });

  it('writes the frozen card with what it waits for', () => {
    const why: Why = { code: 'frozen', by: 'lead', reason: ' Waiting\n on the review. ', until_cards: [5, 6], until_request: 3 };
    expect(whyText(why, 'x')).toBe('Is frozen by Lead (until cards 5, 6 and request 3): Waiting on the review.');
    setLocale('fr');
    expect(whyText(why, 'x')).toBe('Est gelée par Lead (jusqu’aux cartes 5, 6 et à la demande 3) : Waiting on the review.');
  });

  it('says one card in the singular and names the reserved actors', () => {
    const why: Why = { code: 'frozen', by: 'user', reason: 'Stop', until_cards: [5], until_request: null };
    setLocale('fr');
    expect(whyText(why, 'x')).toBe('Est gelée par Utilisateur (jusqu’à la carte 5) : Stop.');
  });

  it('falls back on the server sentence for a code it does not know', () => {
    const why = { code: 'from_the_future' } as unknown as Why;
    expect(whyText(why, 'The server says so.')).toBe('The server says so.');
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
