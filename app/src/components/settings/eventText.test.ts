import { afterEach, describe, expect, it } from 'vitest';
import type { BoardEvent } from '../../api/types';
import { setLocale, t } from '../../i18n';
import { eventText, familyOf, KNOWN_FAMILIES, KNOWN_KINDS } from './eventText';

const event = (kind: string, data: object = {}): BoardEvent =>
  ({ id: 1, at: 1000, actor: 'user', kind, card_id: null, data }) as BoardEvent;

afterEach(() => {
  setLocale('en');
  window.localStorage.clear();
});

describe('eventText', () => {
  it('t04_every_known_kind_has_a_sentence_in_both_languages_with_no_place_left_empty', () => {
    for (const locale of ['en', 'fr'] as const) {
      setLocale(locale);
      for (const kind of Object.keys(KNOWN_KINDS)) {
        expect(t(`insights.event.${kind}`), `${locale} ${kind}`).not.toBe(`insights.event.${kind}`);
        const text = eventText(event(kind, { to: 'x', from: 'y', slug: 'demo' }));
        expect(text, `${locale} ${kind}`).not.toMatch(/\{\w+\}/);
      }
      for (const family of KNOWN_FAMILIES) {
        expect(t(`insights.family.${family.slice(0, -1)}`), family).not.toMatch(/^insights\./);
      }
    }
  });

  it('t04_a_known_kind_is_worded_from_its_data', () => {
    expect(eventText(event('card.moved', { from: 'todo', to: 'in_progress' }))).toBe(
      'Card moved from todo to in_progress',
    );
    expect(eventText(event('card.merged', { sha: '0123456789abcdef' }))).toBe('Card merged (0123456)');
    expect(eventText(event('card.updated', { assignee: { from: null, to: 'worker' }, title: {} }))).toBe(
      'Card updated: assignee, title',
    );
    // A field the data lacks is a dash, never a blank place.
    expect(eventText(event('card.moved', {}))).toBe('Card moved from — to —');
    setLocale('fr');
    expect(eventText(event('card.moved', { from: 'todo', to: 'review' }))).toBe('Carte déplacée de todo à review');
  });

  it('t04_the_address_of_a_pull_request_is_shown_whole', () => {
    const url = 'https://forge.invalid/a-rather-long-owner/a-rather-long-repository/pull/1234';
    expect(eventText(event('card.pull_request_opened', { url }))).toBe(`Pull request opened: ${url}`);
  });

  it('t04_a_list_in_the_data_is_a_count_never_raw_json', () => {
    expect(eventText(event('server.recovered', { runs: [] }))).toBe('Server recovered: 0 open run(s) closed');
    expect(eventText(event('server.recovered', { runs: [4, 7] }))).toBe('Server recovered: 2 open run(s) closed');
    const synced = eventText(
      event('skills.synced', { written: [], replaced: ['code-review/SKILL.md'], kept: ['a', 'b'] }),
    );
    expect(synced).toBe('Skills synced: 0 written, 1 replaced, 2 kept');
    setLocale('fr');
    expect(eventText(event('server.recovered', { runs: [4, 7] }))).not.toMatch(/[[\]"]/);
  });

  it('t04_an_unknown_kind_is_its_name_and_the_keys_of_its_data', () => {
    expect(eventText(event('future.thing'))).toBe('future.thing');
    expect(eventText(event('future.thing', { a: 1, b: 2 }))).toBe('future.thing (a, b)');
    // « hasOwn »: a kind named like an object's own member is not a known one.
    expect(eventText(event('constructor'))).toBe('constructor');
  });

  it('t04_a_long_value_is_cut', () => {
    expect(eventText(event('setting.changed', { key: 'k', to: 'x'.repeat(200) })).length).toBeLessThan(100);
  });

  it('t04_the_family_of_a_kind_is_written_with_its_dot', () => {
    expect(familyOf('run.ended')).toBe('run.');
    expect(familyOf('odd')).toBe('odd');
  });
});
