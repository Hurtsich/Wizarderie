import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../../shell/browser';
import { Answers } from './Answers';

const answer = (over: Record<string, unknown>) =>
  ({
    id: 12,
    kind: 'decision',
    card_id: 3,
    text: 'Which way?',
    asked_by: 'worker-1',
    asked_at: 1,
    form: {},
    run_id: null,
    answered_at: 2,
    answered_by: 'user',
    applied_at: null,
    applied_by: null,
    applied_note: null,
    withdrawn_at: null,
    ...over,
  }) as never;

describe('Answers', () => {
  beforeEach(() => setStoredToken('user-token'));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t01_an_answer_an_agent_will_apply_is_not_offered_to_the_user', () => {
    const fetchMock = vi.fn(async () => new Response(JSON.stringify({}), { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Answers answers={[answer({ agent_applies: true })]} actor={{ type: 'human' }} />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    // The agent of the card is the one that will do it: the page says so and offers nothing.
    expect(screen.getByText(/the agent of the card will apply it/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Mark applied' })).toBeNull();
    expect(screen.queryByPlaceholderText('What was done (optional)')).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('t01_an_answer_no_agent_will_apply_is_offered_to_the_user', () => {
    const fetchMock = vi.fn(async () => new Response(JSON.stringify({}), { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Answers answers={[answer({ agent_applies: false })]} actor={{ type: 'human' }} />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    const button = screen.getByRole('button', { name: 'Mark applied' });
    expect(screen.queryByText(/the agent of the card will apply it/)).toBeNull();
    fireEvent.click(button);
    expect(fetchMock).not.toHaveBeenCalled();
  });
});
