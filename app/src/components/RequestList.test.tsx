import { cleanup, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, describe, expect, it } from 'vitest';
import type { Request } from '../api/types';
import { RequestList } from './RequestList';

afterEach(cleanup);

const request: Request = {
  id: 7,
  card_id: 3,
  kind: 'validation',
  text: 'Is the new palette fine?',
  form: {},
  asked_by: 'worker-1',
  asked_at: 1_700_000_000_000,
};

describe('RequestList', () => {
  it('t14_each_line_keeps_its_attribute_and_links_to_the_page_of_its_request', () => {
    const { container } = render(
      <MemoryRouter>
        <RequestList
          requests={[request, { ...request, id: 8, text: 'And the logo?' }]}
          actor={{ type: 'lead' }}
          onAnswer={async () => {}}
          onWithdraw={async () => {}}
        />
      </MemoryRouter>,
    );
    expect([...container.querySelectorAll('li[data-request-id]')].map((li) => li.getAttribute('data-request-id'))).toEqual([
      '7',
      '8',
    ]);
    expect(screen.getByRole('link', { name: 'Is the new palette fine?' }).getAttribute('href')).toBe('/requests/7');
    expect(screen.getByRole('link', { name: 'And the logo?' }).getAttribute('href')).toBe('/requests/8');
  });

  it('t14b_a_request_with_an_empty_form_is_answered_in_the_list_itself', () => {
    render(
      <RequestList requests={[request]} actor={{ type: 'human' }} onAnswer={async () => {}} onWithdraw={async () => {}} />,
    );
    expect(screen.getAllByRole('radio')).toHaveLength(2);
    expect(screen.getByRole('button', { name: 'Submit answer' })).toBeTruthy();
    // Outside a router the line is still a link, a plain one.
    expect(screen.getByRole('link', { name: 'Is the new palette fine?' }).getAttribute('href')).toBe('/requests/7');
  });

  it('t14c_an_answered_line_tells_the_user_it_is_theirs_and_anyone_else_whose_it_is', () => {
    const answered = { ...request, answered_by: 'user', answered_at: 1_700_000_100_000 };
    const shown = (type: 'human' | 'lead') => (
      <RequestList requests={[answered]} actor={{ type }} onAnswer={async () => {}} onWithdraw={async () => {}} />
    );
    const { rerender } = render(shown('human'));
    expect(screen.getByText(/^Your answer, at /)).toBeTruthy();
    rerender(shown('lead'));
    expect(screen.getByText(/^Answered by the user at /)).toBeTruthy();
    expect(screen.queryByText(/Your answer/)).toBeNull();
  });

  it('t14d_who_asked_and_who_applied_are_said_to_the_one_who_reads', () => {
    const applied = {
      ...request,
      asked_by: 'user',
      answered_by: 'user',
      answered_at: 1_700_000_100_000,
      applied_by: 'user',
      applied_at: 1_700_000_200_000,
    };
    const shown = (type: 'human' | 'lead') => (
      <RequestList requests={[applied]} actor={{ type }} onAnswer={async () => {}} onWithdraw={async () => {}} />
    );
    const { rerender } = render(shown('human'));
    expect(screen.getByText(/^Your request, at /)).toBeTruthy();
    expect(screen.getByText(/^Applied by you at /)).toBeTruthy();
    rerender(shown('lead'));
    expect(screen.getByText(/^Asked by the user at /)).toBeTruthy();
    expect(screen.getByText(/^Applied by the user at /)).toBeTruthy();
  });
});
