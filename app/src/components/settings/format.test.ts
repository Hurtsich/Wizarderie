import { afterEach, describe, expect, it } from 'vitest';
import type { UsageSum } from '../../api/types';
import { setLocale } from '../../i18n';
import { bytes, cost, duration, share, tokens } from './format';

function usageSum(overrides: Partial<UsageSum> = {}): UsageSum {
  return {
    cache_read_tokens: 0,
    cache_write_tokens: 0,
    cost_usd: null,
    input_tokens: 0,
    output_tokens: 0,
    runs: 0,
    runs_without_cost: 0,
    ...overrides,
  };
}

afterEach(() => {
  setLocale('en');
});

describe('format', () => {
  for (const locale of ['en', 'fr'] as const) {
    it(`t03_duration_edges_in_${locale}`, () => {
      setLocale(locale);
      expect(duration(null)).toBe('—');
      expect(duration(undefined)).toBe('—');
      expect(duration(0)).toBe('0 s');
      expect(duration(60)).toBe('1 min');
      expect(duration(3 * 3600 + 12 * 60)).toBe('3 h 12');
      expect(duration(11 * 86_400)).toBe(locale === 'en' ? '11 d' : '11 j');
      expect(duration(11 * 86_400 + 2 * 3600)).toBe(locale === 'en' ? '11 d 2 h' : '11 j 2 h');
    });

    it(`t03_share_edges_in_${locale}`, () => {
      setLocale(locale);
      expect(share(null)).toBe(locale === 'en' ? 'unknown' : 'inconnu');
      expect(share(undefined)).toBe(locale === 'en' ? 'unknown' : 'inconnu');
      expect(share(0)).toBe('0 %');
      expect(share(0.416)).toBe('42 %');
      expect(share(1)).toBe('100 %');
    });

    it(`t03_cost_edges_in_${locale}`, () => {
      setLocale(locale);
      const unknown = locale === 'en' ? 'unknown' : 'inconnu';
      expect(cost(usageSum({ runs: 0, cost_usd: null }))).toBe(unknown);
      expect(cost(usageSum({ runs: 2, runs_without_cost: 2, cost_usd: 0 }))).toBe(unknown);
      expect(cost(usageSum({ runs: 2, runs_without_cost: 2, cost_usd: null }))).toBe(unknown);
      expect(cost(usageSum({ runs: 3, runs_without_cost: 0, cost_usd: 1.2 }))).toBe('$1.20');
      expect(cost(usageSum({ runs: 1, runs_without_cost: 0, cost_usd: 0.0017 }))).toBe('$0.0017');
      expect(cost(usageSum({ runs: 1, runs_without_cost: 0, cost_usd: 0.01 }))).toBe('$0.01');
      expect(cost(usageSum({ runs: 1, runs_without_cost: 0, cost_usd: 0 }))).toBe('$0.00');
      expect(cost(usageSum({ runs: 3, runs_without_cost: 2, cost_usd: 1.2 }))).toBe(
        locale === 'en' ? 'at least $1.20' : 'au moins $1.20',
      );
    });

    it(`says bytes in the unit a reader counts them in, in ${locale}`, () => {
      setLocale(locale);
      const [b, k, m, g] = locale === 'en' ? ['bytes', 'KB', 'MB', 'GB'] : ['octets', 'Ko', 'Mo', 'Go'];
      const point = locale === 'en' ? '.' : ',';
      expect(bytes(512)).toBe(`512 ${b}`);
      expect(bytes(1023)).toBe(`1023 ${b}`);
      expect(bytes(1024)).toBe(`1 ${k}`);
      expect(bytes(4096)).toBe(`4 ${k}`);
      expect(bytes(2_484_392)).toBe(`2${point}4 ${m}`);
      expect(bytes(1024 * 1024 - 1)).toBe(`1 ${m}`);
      expect(bytes(3 * 1024 ** 3)).toBe(`3 ${g}`);
      expect(duration(97)).toBe('1 min 37');
    });

    it(`t03_tokens_edges_in_${locale}`, () => {
      setLocale(locale);
      expect(tokens(0)).toBe('0');
      expect(tokens(512)).toBe('512');
      expect(tokens(1500)).toBe('1.5 k');
      expect(tokens(1_200_000)).toBe('1.2 M');
    });
  }
});
