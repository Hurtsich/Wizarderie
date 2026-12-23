import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Actor, Request } from '../../api/types';
import { setLocale } from '../../i18n';
import { AnswerShown } from './AnswerShown';

afterEach(() => {
  cleanup();
  setLocale('en');
});

const answered: Request = {
  id: 7,
  card_id: 3,
  kind: 'decision',
  text: 'Which width?',
  form: {
    options: [
      { id: 'keep', label: 'Keep 11 mm', recommended: false },
      { id: 'wider', label: 'Go to 12 mm', recommended: true },
    ],
    fields: [
      { id: 'by_when', label: 'Needed by', kind: { type: 'text' }, required: false },
      { id: 'reprint', label: 'Reprint all', kind: { type: 'check' }, required: false },
    ],
  },
  asked_by: 'worker-1',
  asked_at: 1_700_000_000_000,
  answer: { choice: 'wider', values: { by_when: 'Friday', reprint: false }, text: 'Use the grey filament.' },
  answered_by: 'user',
  answered_at: 1_700_000_100_000,
};

describe('AnswerShown', () => {
  it('t07_shows_the_option_by_its_label_the_values_by_theirs_the_words_and_who_applied_it', () => {
    const { rerender } = render(<AnswerShown request={answered} actor={{ type: 'human' }} />);
    expect(screen.getByText('Go to 12 mm')).toBeTruthy();
    expect(screen.queryByText('wider')).toBeNull();
    expect(screen.getByText('Needed by:')).toBeTruthy();
    expect(screen.getByText('Friday')).toBeTruthy();
    expect(screen.getByText('Reprint all:')).toBeTruthy();
    expect(screen.getByText('no')).toBeTruthy();
    expect(screen.getByText('Use the grey filament.')).toBeTruthy();
    expect(screen.getByText('Answer to apply')).toBeTruthy();

    rerender(
      <AnswerShown
        actor={{ type: 'human' }}
        request={{ ...answered, applied_by: 'lead', applied_at: 1_700_000_200_000, applied_note: 'reprinted' }}
      />,
    );
    expect(screen.queryByText('Answer to apply')).toBeNull();
    expect(screen.getByText(/Applied by the lead/)).toBeTruthy();
    expect(screen.getByText(/reprinted/)).toBeTruthy();
  });

  it('t07b_a_trial_shows_the_verdict_in_words_and_marking_applied_sends_the_note', async () => {
    const onApplied = vi.fn(async () => {});
    render(
      <AnswerShown
        actor={{ type: 'human' }}
        request={{ ...answered, kind: 'trial', form: {}, answer: { choice: 'failed', text: 'it jammed' } }}
        onApplied={onApplied}
      />,
    );
    expect(screen.getByText('It failed')).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/What was done/), { target: { value: ' fixed ' } });
    fireEvent.click(screen.getByRole('button', { name: 'Mark applied' }));
    await waitFor(() => expect(onApplied).toHaveBeenCalledWith('fixed'));
  });

  it('t07c_a_withdrawn_request_is_never_to_apply', () => {
    render(<AnswerShown actor={{ type: 'human' }} request={{ ...answered, withdrawn_at: 1_700_000_300_000 }} onApplied={async () => {}} />);
    expect(screen.queryByText('Answer to apply')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Mark applied' })).toBeNull();
  });

  it.each<[string, 'en' | 'fr', Actor, RegExp]>([
    ['the user', 'en', { type: 'human' }, /^Your answer, on .+ at /],
    ['the user', 'fr', { type: 'human' }, /^Votre réponse, le .+ à /],
    ['the lead', 'en', { type: 'lead' }, /^Answered by the user on .+ at /],
    ['the lead', 'fr', { type: 'lead' }, /^Réponse de l’utilisateur le .+ à /],
  ])('t07d_who_answered_is_told_to_%s_in_%s', (_, locale, actor, line) => {
    setLocale(locale);
    render(<AnswerShown request={answered} actor={actor} />);
    expect(screen.getByRole('heading', { level: 3 }).textContent).toMatch(line);
  });
});
