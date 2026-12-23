import fs from 'node:fs';
import path from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import type { BoardEvent } from '../../api/types';
import { setLocale, t } from '../../i18n';
import { eventText, familyOf, KNOWN_FAMILIES, KNOWN_KINDS } from './eventText';

const event = (kind: string, data: object = {}): BoardEvent =>
  ({ id: 1, at: 1000, actor: 'user', kind, card_id: null, data }) as BoardEvent;

type SchemaEnum = { enum: string[] };
function loadSchemas(): Record<string, SchemaEnum> {
  const file = path.resolve(import.meta.dirname, '../../../../openapi.json');
  const api = JSON.parse(fs.readFileSync(file, 'utf8')) as {
    components: { schemas: Record<string, SchemaEnum> };
  };
  return api.components.schemas;
}

afterEach(() => {
  setLocale('en');
  window.localStorage.clear();
});

describe('eventText', () => {
  it('t04_every_known_kind_has_a_sentence_in_both_languages_with_no_place_left_empty', () => {
    for (const locale of ['en', 'fr'] as const) {
      setLocale(locale);
      for (const kind of Object.keys(KNOWN_KINDS)) {
        if (kind === 'server.recovered') {
          expect(t('insights.event.server.recovered.zero'), locale).not.toMatch(/^insights\./);
          expect(t('insights.event.server.recovered.one'), locale).not.toMatch(/^insights\./);
          expect(t('insights.event.server.recovered.many'), locale).not.toMatch(/^insights\./);
        } else {
          expect(t(`insights.event.${kind}`), `${locale} ${kind}`).not.toBe(`insights.event.${kind}`);
        }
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
      'Card moved: To do → In progress',
    );
    expect(eventText(event('card.merged', { sha: '0123456789abcdef' }))).toBe('Card merged (0123456)');
    expect(eventText(event('card.updated', { assignee: { from: null, to: 'worker' }, title: {} }))).toBe(
      'Card updated: assignee, title',
    );
    // A field the data lacks is a dash, never a blank place.
    expect(eventText(event('card.moved', {}))).toBe('Card moved: — → —');
    setLocale('fr');
    expect(eventText(event('card.moved', { from: 'in_progress', to: 'review' }))).toBe(
      'Carte déplacée : En cours → En relecture',
    );
    expect(eventText(event('card.reviewed', { verdict: 'approve' }))).toBe('Verdict de relecture : Approuvée');
    expect(eventText(event('card.returned', { cause: 'pull_request_closed' }))).toBe(
      'Carte renvoyée (la pull request a été fermée sans fusion)',
    );
    expect(eventText(event('request.asked', { kind: 'validation' }))).toBe('Demande posée (validation)');
    expect(eventText(event('project.updated', { merge_mode: { from: 'local', to: 'pull_request' } }))).toBe(
      'Projet modifié : mode de fusion',
    );
    expect(eventText(event('setting.changed', { key: 'dispatcher.paused', to: 'on' }))).toBe(
      'Réglage pause du dispatcher mis à activé',
    );
  });

  it('t04_a_merge_run_start_has_no_dashes', () => {
    expect(eventText(event('run.started', { kind: 'merge', role: null, harness: null }))).toBe('Merge started');
    setLocale('fr');
    expect(eventText(event('run.started', { kind: 'merge', role: null, harness: null }))).toBe('Fusion démarrée');
  });

  it('t04_every_engine_enum_value_has_a_label_in_both_languages', () => {
    const schemas = loadSchemas();
    const checks: [string, string, (value: string) => string][] = [
      ['Status', 'status', (v) => eventText(event('card.moved', { from: v, to: v }))],
      ['RunKind', 'run.kind', (v) => eventText(event('run.ended', { kind: v, outcome: 'succeeded', cause: 'merged' }))],
      ['Outcome', 'insights.outcome', (v) => eventText(event('run.ended', { kind: 'work', outcome: v, cause: 'delivered' }))],
      ['EndCause', 'cause', (v) => eventText(event('card.returned', { cause: v }))],
      ['RequestKind', 'request.kind', (v) => eventText(event('request.asked', { kind: v }))],
      ['Delivery', 'insights.delivery', (v) => eventText(event('run.message', { delivery: v }))],
    ];
    for (const locale of ['en', 'fr'] as const) {
      setLocale(locale);
      for (const [schema, prefix, render] of checks) {
        const values = schemas[schema].enum;
        expect(values.length, schema).toBeGreaterThan(0);
        for (const value of values) {
          const key = `${prefix}.${value}`;
          expect(t(key), `${locale} ${schema}.${value}`).not.toBe(key);
          const rendered = render(value);
          expect(rendered, `${locale} ${schema}.${value}`).not.toContain('—');
          if (value.includes('_')) {
            expect(rendered, `${locale} ${schema}.${value}`).not.toContain(value);
          }
        }
      }
      for (const verdict of schemas.Verdict.enum) {
        const rendered = eventText(event('card.reviewed', { verdict }));
        expect(rendered, `${locale} Verdict.${verdict}`).not.toContain(verdict);
      }
      for (const how of ['hand', 'validated', 'cards', 'request', 'cards_and_request']) {
        const rendered = eventText(event('card.unfrozen', { how }));
        expect(rendered, `${locale} unfrozen.${how}`).not.toContain(how.includes('_') ? how : `insights.`);
        expect(t(`insights.unfrozen.${how}`), `${locale} unfrozen.${how}`).not.toBe(`insights.unfrozen.${how}`);
      }
      for (const key of ['name', 'main_branch', 'verify_cmd', 'description', 'status', 'merge_mode']) {
        expect(t(`insights.projectField.${key}`), `${locale} projectField.${key}`).not.toBe(
          `insights.projectField.${key}`,
        );
      }
      for (const key of ['title', 'description', 'priority', 'assignee', 'reviewer', 'parent_id', 'repo']) {
        expect(t(`insights.cardField.${key}`), `${locale} cardField.${key}`).not.toBe(
          `insights.cardField.${key}`,
        );
      }
      for (const key of [
        'delegation',
        'review.cross_harness',
        'dispatcher.max_runs',
        'dispatcher.paused',
        'run.max_secs',
        'merge.verify_max_secs',
        'runs.keep_days',
        'lead.project',
        'ui.language',
        'ui.theme',
        'ui.location',
      ]) {
        expect(t(`insights.setting.${key}`), `${locale} setting.${key}`).not.toBe(`insights.setting.${key}`);
      }
    }
  });

  it('t04_an_unknown_enum_code_stays_visible_and_never_blank', () => {
    setLocale('fr');
    expect(eventText(event('card.moved', { from: 'todo', to: 'archived_later' }))).toBe(
      'Carte déplacée : À faire → archived_later',
    );
    expect(eventText(event('card.reviewed', { verdict: 'deferred' }))).toBe('Verdict de relecture : deferred');
    expect(eventText(event('card.returned', { cause: 'future_cause' }))).toBe('Carte renvoyée (future_cause)');
    expect(eventText(event('request.asked', { kind: 'future_kind' }))).toBe('Demande posée (future_kind)');
    expect(eventText(event('run.ended', { kind: 'future_kind', outcome: 'future_out', cause: 'future_cause' }))).toBe(
      'Exécution terminée : future_kind, future_out (future_cause)',
    );
    expect(eventText(event('setting.changed', { key: 'future.setting', to: 'weird_value' }))).toBe(
      'Réglage future.setting mis à weird_value',
    );
  });

  it('t04_the_address_of_a_pull_request_is_shown_whole', () => {
    const url = 'https://forge.invalid/a-rather-long-owner/a-rather-long-repository/pull/1234';
    expect(eventText(event('card.pull_request_opened', { url }))).toBe(`Pull request opened: ${url}`);
  });

  it('t04_a_list_in_the_data_is_a_count_never_raw_json', () => {
    expect(eventText(event('server.recovered', { runs: [] }))).toBe('Server recovered: 0 open runs closed');
    expect(eventText(event('server.recovered', { runs: [4] }))).toBe('Server recovered: 1 open run closed');
    expect(eventText(event('server.recovered', { runs: [4, 7] }))).toBe('Server recovered: 2 open runs closed');
    const synced = eventText(
      event('skills.synced', { written: [], replaced: ['code-review/SKILL.md'], kept: ['a', 'b'] }),
    );
    expect(synced).toBe('Skills synced: 0 written, 1 replaced, 2 kept');
    setLocale('fr');
    expect(eventText(event('server.recovered', { runs: [] }))).toBe('Serveur rétabli : 0 exécution ouverte close');
    expect(eventText(event('server.recovered', { runs: [4] }))).toBe('Serveur rétabli : 1 exécution ouverte close');
    expect(eventText(event('server.recovered', { runs: [4, 7] }))).toBe(
      'Serveur rétabli : 2 exécutions ouvertes closes',
    );
    expect(
      eventText(event('skills.synced', { written: [], replaced: ['code-review/SKILL.md'], kept: ['a', 'b'] })),
    ).toBe('Compétences synchronisées : 0 écrite, 1 remplacée, 2 gardées');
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
