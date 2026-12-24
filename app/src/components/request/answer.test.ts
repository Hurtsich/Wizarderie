import { describe, expect, it } from 'vitest';
import type { Request } from '../../api/types';
import { choices, orderedOptions, problems, toAnswer, type Draft } from './answer';

/** The decision of the plan's §7.1, with one field of each kind that the tests below need. */
const decision: Request = {
  id: 7,
  card_id: 3,
  kind: 'decision',
  text: 'Which width for the tile’s glyph?',
  form: {
    options: [
      { id: 'keep', label: 'Keep 11 mm', recommended: false },
      { id: 'wider', label: 'Go to 12 mm', recommended: true },
    ],
    why: 'The reprint is cheap.',
    fields: [
      { id: 'by_when', label: 'Needed by', kind: { type: 'text' }, required: true },
      { id: 'grams', label: 'Weight', kind: { type: 'number', unit: 'g' }, required: false },
      { id: 'reprint', label: 'Reprint', kind: { type: 'check' }, required: false },
      { id: 'note', label: 'Note', kind: { type: 'long' }, required: false },
    ],
  },
  asked_by: 'worker-1',
  asked_at: 1_700_000_000_000,
};

const trial: Request = { ...decision, kind: 'trial', form: {} };
const validation: Request = { ...decision, kind: 'validation', form: {} };

const draft = (over: Partial<Draft> = {}): Draft => ({ choice: null, values: {}, text: '', ...over });

describe('what the form offers', () => {
  it('t01_a_decision_offers_its_options_then_none_and_a_trial_its_two_verdicts', () => {
    // `wider` is the recommended one.
    expect(choices(decision).map((c) => c.id)).toEqual(['wider', 'keep', 'none']);
    expect(choices(decision)[1]?.label).toBe('Keep 11 mm');
    expect(choices(trial).map((c) => c.id)).toEqual(['passed', 'failed']);
    expect(choices(validation).map((c) => c.id)).toEqual(['approved', 'changes']);
  });
});

describe('what stops an answer', () => {
  it('t02_problems_names_what_the_server_would_refuse', () => {
    const ready = draft({ choice: 'wider', values: { by_when: 'Friday' } });
    expect(problems(decision, ready)).toEqual([]);

    // No choice: a reply in words alone does not answer.
    expect(problems(decision, draft({ values: { by_when: 'Friday' }, text: 'words' }))).toEqual([
      'request.problem.choice',
    ]);
    // `none` needs words; with them, the required field may stay empty.
    expect(problems(decision, draft({ choice: 'none' }))).toEqual(['request.problem.noneText']);
    expect(problems(decision, draft({ choice: 'none', text: 'something else' }))).toEqual([]);
    // A verdict that says no needs words, one that says yes does not.
    expect(problems(trial, draft({ choice: 'failed' }))).toEqual(['request.problem.verdictText']);
    expect(problems(trial, draft({ choice: 'failed', text: '   ' }))).toEqual(['request.problem.verdictText']);
    expect(problems(trial, draft({ choice: 'passed' }))).toEqual([]);
    expect(problems(validation, draft({ choice: 'changes', text: 'the corner' }))).toEqual([]);
    // A required field empty, then blank.
    expect(problems(decision, draft({ choice: 'keep' }))).toEqual(['request.problem.required']);
    expect(problems(decision, draft({ choice: 'keep', values: { by_when: '  ' } }))).toEqual([
      'request.problem.required',
    ]);
    // A number field holding letters, then a number.
    const letters = draft({ choice: 'keep', values: { by_when: 'x', grams: 'twelve' } });
    expect(problems(decision, letters)).toEqual(['request.problem.number']);
    expect(problems(decision, draft({ choice: 'keep', values: { by_when: 'x', grams: '12.5' } }))).toEqual([]);
  });

  it('t02b_a_decision_of_i1_with_no_option_needs_no_choice', () => {
    const free: Request = { ...decision, form: {} };
    expect(problems(free, draft())).toEqual([]);
  });
});

describe('what an answer is', () => {
  it('t03_to_answer_types_the_values_and_leaves_an_empty_field_out', () => {
    const a = toAnswer(
      decision,
      draft({ choice: 'wider', values: { by_when: 'Friday', grams: '12.5', note: '  ' }, text: ' hi ' }),
    );
    expect(a).toEqual({ choice: 'wider', values: { by_when: 'Friday', grams: 12.5 }, text: 'hi' });
    expect(typeof a.values?.grams).toBe('number');

    // A checkbox nobody touched has no key; ticked it is true; ticked then unticked it is false.
    expect(toAnswer(decision, draft({ choice: 'keep' })).values).toEqual({});
    expect(toAnswer(decision, draft({ choice: 'keep', values: { reprint: true } })).values).toEqual({
      reprint: true,
    });
    expect(toAnswer(decision, draft({ choice: 'keep', values: { reprint: false } })).values).toEqual({
      reprint: false,
    });
    // An empty text field has no key, and neither has the words.
    const bare = toAnswer(decision, draft({ choice: 'keep', values: { by_when: '' } }));
    expect(bare).toEqual({ choice: 'keep', values: {} });
    expect('text' in bare).toBe(false);
  });
});

describe('the order of the options', () => {
  it('is_the_same_in_the_form_as_above_it_the_recommended_one_first', () => {
    const asked: Request = {
      ...decision,
      form: { ...decision.form, options: [{ id: 'vider', label: 'vider' }, { id: 'clear', label: 'clear', recommended: true }] },
    };
    expect(orderedOptions(asked).map((o) => o.id)).toEqual(['clear', 'vider']);
    expect(choices(asked).map((c) => c.id)).toEqual(['clear', 'vider', 'none']);
  });
});
