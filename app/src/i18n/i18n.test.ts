import fs from 'node:fs';
import path from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import fr from './fr.json';
import {
  actorName,
  CATALOGUE_FILES,
  dateLocale,
  followServer,
  getLocale,
  mergeCatalogue,
  setLocale,
  t,
} from './index';

/** The merged catalogue of each language: every file of the language, one after the other. */
const en = mergeCatalogue(CATALOGUE_FILES.en);
const frMerged = mergeCatalogue(CATALOGUE_FILES.fr);

/** Keys written in more than one file of a language. */
function duplicates(files: Record<string, Record<string, string>>): string[] {
  const seen = new Map<string, number>();
  for (const file of Object.values(files)) {
    for (const key of Object.keys(file)) seen.set(key, (seen.get(key) ?? 0) + 1);
  }
  return [...seen].filter(([, count]) => count > 1).map(([key]) => key);
}

const places = (text: string) => (text.match(/\{\w+\}/g) ?? []).sort();

const speak = (language: string) => vi.spyOn(navigator, 'language', 'get').mockReturnValue(language);

afterEach(() => {
  vi.restoreAllMocks();
  // `setLocale` writes the storage: cleared after it, so that no test inherits a choice.
  setLocale('en');
  window.localStorage.clear();
});

describe('catalogues', () => {
  it('hold the same keys', () => {
    const missing = Object.keys(en).filter((key) => !Object.hasOwn(frMerged, key));
    const extra = Object.keys(frMerged).filter((key) => !Object.hasOwn(en, key));
    expect({ missing, extra }).toEqual({ missing: [], extra: [] });
  });

  it('t04_hold_the_same_keys_in_each_area_file', () => {
    for (const area of Object.keys(CATALOGUE_FILES.en)) {
      expect(Object.keys(CATALOGUE_FILES.fr[area] ?? {}).sort(), area).toEqual(
        Object.keys(CATALOGUE_FILES.en[area]).sort(),
      );
    }
  });

  it('t04_refuse_a_key_written_in_two_files_of_one_language', () => {
    for (const files of Object.values(CATALOGUE_FILES)) expect(duplicates(files)).toEqual([]);
    // The check can fail: the same key in two files is named.
    expect(duplicates({ base: { 'a.b': 'x' }, home: { 'a.b': 'y', 'c.d': 'z' } })).toEqual(['a.b']);
  });

  it('fill the same places in each text', () => {
    for (const [key, text] of Object.entries(en)) {
      expect(places(frMerged[key] ?? ''), key).toEqual(places(text));
    }
  });

  it('name every cause a run can end for', () => {
    const file = path.resolve(import.meta.dirname, '../../../openapi.json');
    const api = JSON.parse(fs.readFileSync(file, 'utf8')) as {
      components: { schemas: { EndCause: { enum: string[] } } };
    };
    const causes = api.components.schemas.EndCause.enum;
    expect(causes.length).toBeGreaterThan(0);
    expect(causes.filter((cause) => !Object.hasOwn(en, `cause.${cause}`))).toEqual([]);
  });
});

describe('the language', () => {
  it('is the one of the system until somebody picks one', async () => {
    for (const [language, expected] of [
      ['fr-CA', 'fr'],
      ['FR', 'fr'],
      ['de-DE', 'en'],
    ]) {
      speak(language);
      vi.resetModules();
      const fresh = await import('./index');
      expect(fresh.getLocale(), language).toBe(expected);
      expect(document.documentElement.lang).toBe(expected);
    }
  });

  it('picked in this browser is kept for the next page', async () => {
    speak('en-US');
    setLocale('fr');
    vi.resetModules();
    const fresh = await import('./index');
    expect(fresh.getLocale()).toBe('fr');
  });

  it('dates in the system’s variant only when it speaks the chosen language', () => {
    speak('fr-CA');
    setLocale('fr');
    expect(dateLocale()).toBe('fr-CA');
    setLocale('en');
    expect(dateLocale()).toBe('en');
  });

  it('translates the reserved actors and leaves a role as it is', () => {
    setLocale('fr');
    expect(t('nav.board')).toBe(fr['nav.board']);
    expect(actorName('user')).toBe(fr['auth.actorHuman']);
    expect(actorName('worker-1')).toBe('worker-1');
  });

  it('set on the server wins for the user, and unset gives the system back', () => {
    speak('en-US');
    setLocale('en');
    followServer('fr', true);
    expect(getLocale()).toBe('fr');
    followServer(null, true);
    expect(getLocale()).toBe('en');
    expect(window.localStorage.length).toBe(0);
  });

  it('picked by anyone else is kept over the user’s setting', () => {
    speak('en-US');
    followServer('fr', false);
    expect(getLocale()).toBe('fr');
    setLocale('en');
    followServer('fr', false);
    expect(getLocale()).toBe('en');
  });
});
