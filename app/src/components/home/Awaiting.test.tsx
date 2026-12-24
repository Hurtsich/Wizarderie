import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../../shell/browser';
import { Awaiting } from './Awaiting';

const approvedAway = {
  count: 1,
  last_event: 1,
  lead_present: false,
  answers: [],
  sessions: [],
  awaiting: {
    requests: [],
    validations: [
      {
        card: { id: 7, title: 'Blocked card', status: 'review', since: 1, gesture_for: null },
        approved_by: 'qc-1',
        lead_validates: true,
      },
    ],
    reviews: [],
    gestures: [],
    mentions: [],
  },
};

describe('Awaiting', () => {
  beforeEach(() => setStoredToken('user-token'));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t01_without_a_lead_the_card_nobody_else_will_validate_is_the_user_s_with_its_button', async () => {
    const fetchMock = vi.fn(async () => new Response(JSON.stringify({ read: 1 }), { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    const onValidate = vi.fn();
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Awaiting home={approvedAway as never} actor={{ type: 'human' }} onValidate={onValidate} />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    // The card waits for the user, in the block of what is theirs to validate.
    expect(screen.getByText('Blocked card')).toBeTruthy();
    expect(document.querySelector('[data-block="validations"]')).not.toBeNull();
    expect(document.querySelector('[data-block="lead"]')).toBeNull();

    // The validation is offered on the spot, and one click carries it.
    const button = document.querySelector('[data-validate-card="7"]') as HTMLElement;
    expect(button).not.toBeNull();
    fireEvent.click(button);
    expect(onValidate).toHaveBeenCalledWith(7, 'Blocked card');
  });

  it('t01_with_a_lead_present_the_card_it_may_validate_stays_the_lead_s', async () => {
    const fetchMock = vi.fn(async () => new Response(JSON.stringify({ read: 1 }), { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    const onValidate = vi.fn();
    const home = { ...approvedAway, lead_present: true, count: 0 };
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Awaiting home={home as never} actor={{ type: 'human' }} onValidate={onValidate} />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    // As today: the card is listed apart, for the lead, and no button offers it.
    expect(document.querySelector('[data-block="lead"]')).not.toBeNull();
    expect(document.querySelector('[data-validate-card="7"]')).toBeNull();
    expect(onValidate).not.toHaveBeenCalled();
  });

  it('t03_a_card_whose_run_was_stopped_waits_in_its_own_block', async () => {
    const home = {
      ...approvedAway,
      count: 1,
      lead_present: true,
      awaiting: {
        requests: [],
        validations: [],
        reviews: [],
        gestures: [],
        stopped: [{ id: 9, title: 'Long task', status: 'in_progress', since: 1, gesture_for: null }],
        mentions: [],
      },
    };
    const fetchMock = vi.fn(async () => new Response(JSON.stringify({ read: 1 }), { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Awaiting home={home as never} actor={{ type: 'human' }} />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    const block = document.querySelector('[data-block="stopped"]') as HTMLElement;
    expect(block).not.toBeNull();
    expect(within(block).getByText('Long task')).toBeTruthy();
    expect(within(block).getByText('To relaunch')).toBeTruthy();
    // The same words as on the card's tile.
    expect(block.textContent).toContain('Stopped, relaunch it');
  });

  it('t02_clicking_a_mention_marks_that_cards_mentions_read', async () => {
    const fetchMock = vi.fn(async () => new Response(JSON.stringify({ read: 1 }), { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    const home = {
      count: 1,
      last_event: 1,
      answers: [],
      sessions: [],
      awaiting: {
        requests: [],
        validations: [],
        reviews: [],
        gestures: [],
        mentions: [
          {
            id: 1,
            author: 'lead',
            card_id: 42,
            comment_id: 3,
            created_at: 1,
            excerpt: 'look here',
          },
        ],
      },
    } as never;
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Awaiting home={home} actor={{ type: 'human' }} />
        </MemoryRouter>
      </QueryClientProvider>,
    );
    fireEvent.click(screen.getByText(/look here/));
    await waitFor(() => expect(fetchMock).toHaveBeenCalled());
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toContain('/api/mentions/read');
    expect(init.method).toBe('POST');
    expect(JSON.parse(init.body as string)).toEqual({ card: 42 });
  });
});
