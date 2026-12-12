import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Request } from '../../api/types';
import { AnswerForm } from './AnswerForm';

afterEach(cleanup);

const request: Request = {
  id: 7,
  card_id: 3,
  kind: 'decision',
  text: 'Which width?',
  form: {
    options: [
      { id: 'keep', label: 'Keep 11 mm', recommended: false },
      { id: 'wider', label: 'Go to 12 mm', recommended: true },
    ],
    why: 'cheap',
    fields: [
      { id: 'by_when', label: 'Needed by', kind: { type: 'text' }, required: true },
      { id: 'story', label: 'Story', kind: { type: 'long' }, required: false },
      { id: 'grams', label: 'Weight', kind: { type: 'number', unit: 'g' }, required: false },
      { id: 'reprint', label: 'Reprint', kind: { type: 'check' }, required: false },
      { id: 'colour', label: 'Colour', kind: { type: 'choice', options: ['grey', 'white'] }, required: false },
    ],
  },
  asked_by: 'worker-1',
  asked_at: 1_700_000_000_000,
};

describe('AnswerForm', () => {
  it('t04c_has_one_labelled_control_a_field_and_says_in_words_that_a_field_is_required', () => {
    render(<AnswerForm request={request} onSend={async () => {}} />);
    expect(screen.getAllByRole('radio')).toHaveLength(3);
    expect(screen.getByLabelText(/Needed by/).tagName).toBe('INPUT');
    expect(screen.getByText('(required)')).toBeTruthy();
    expect(screen.getByLabelText('Story').tagName).toBe('TEXTAREA');
    expect(screen.getByLabelText(/Weight/).getAttribute('inputmode')).toBe('decimal');
    expect(screen.getByText('g')).toBeTruthy();
    expect((screen.getByLabelText('Reprint') as HTMLInputElement).type).toBe('checkbox');
    const select = screen.getByLabelText('Colour');
    expect(select.tagName).toBe('SELECT');
    expect(within(select).getAllByRole('option').map((o) => o.textContent)).toEqual(['', 'grey', 'white']);
  });

  it('t02c_the_button_waits_and_says_what_is_missing_then_sends_the_typed_answer', async () => {
    const onSend = vi.fn(async () => {});
    render(<AnswerForm request={request} onSend={onSend} />);
    const send = screen.getByRole('button', { name: 'Submit answer' }) as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    expect(screen.getByText('Pick one of the choices.')).toBeTruthy();

    fireEvent.click(screen.getByLabelText('Go to 12 mm'));
    expect(screen.getByText('Fill every required field.')).toBeTruthy();
    expect(send.disabled).toBe(true);

    fireEvent.change(screen.getByLabelText(/Needed by/), { target: { value: 'Friday' } });
    fireEvent.change(screen.getByLabelText(/Weight/), { target: { value: '12.5' } });
    fireEvent.click(screen.getByLabelText('Reprint'));
    fireEvent.change(screen.getByLabelText('Colour'), { target: { value: 'grey' } });
    expect(send.disabled).toBe(false);
    fireEvent.click(send);
    await waitFor(() => expect(onSend).toHaveBeenCalledTimes(1));
    expect(onSend).toHaveBeenCalledWith({
      choice: 'wider',
      values: { by_when: 'Friday', grams: 12.5, reprint: true, colour: 'grey' },
    });
  });

  it('t06c_a_refusal_leaves_the_draft_where_it_was', async () => {
    const onSend = vi.fn(async () => {
      throw new Error('refused');
    });
    render(<AnswerForm request={request} onSend={onSend} error="the server says no" />);
    fireEvent.click(screen.getByLabelText('Keep 11 mm'));
    fireEvent.change(screen.getByLabelText(/Needed by/), { target: { value: 'Friday' } });
    fireEvent.click(screen.getByRole('button', { name: 'Submit answer' }));
    await waitFor(() => expect(onSend).toHaveBeenCalled());
    expect(screen.getByRole('alert').textContent).toBe('the server says no');
    expect((screen.getByLabelText('Keep 11 mm') as HTMLInputElement).checked).toBe(true);
    expect((screen.getByLabelText(/Needed by/) as HTMLInputElement).value).toBe('Friday');
  });
});
