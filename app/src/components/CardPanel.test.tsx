import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, CardDetail, WhyResponse } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { CardPanel } from './CardPanel';

const approvedDetail: CardDetail = {
  id: 10,
  project_id: 1,
  parent_id: null,
  title: 'Approved card',
  description:
    '**Ready** <script>alert(1)</script> [bad](javascript:alert(1)) ![suivi](http://127.0.0.1:9999/pixel.png?secret=exfil) ![badimg](javascript:alert(1))',
  status: 'review',
  position: 1024,
  priority: 'medium',
  assignee: 'worker',
  reviewer: 'qc',
  review_state: 'approved',
  reviewed_by: 'qc-1',
  reviewed_harness: 'claude-code',
  approved_sha: 'deadbeef',
  validated_by: null,
  validated_at: null,
  validated_sha: null,
  delegated: false,
  returned_cause: null,
  frozen: null,
  proposal: null,
  entry_seq: 1,
  entered_at: 1_700_000_000_000,
  rework_rounds: 0,
  merged_sha: null,
  merged_at: null,
  created_by: 'user',
  created_at: 1_700_000_000_000,
  updated_at: 1_700_000_000_000,
  archived_at: null,
  running: null,
  comment_count: 0,
  sub_cards: [],
};

const whyResponse: WhyResponse = {
  why: { code: 'awaiting_validation', approved_by: 'qc-1', delegation: true },
  sentence: 'approved by qc-1: awaiting validation',
};

function stubApiFetch() {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.endsWith('/api/cards/10')) {
        return new Response(JSON.stringify(approvedDetail), { status: 200 });
      }
      if (url.endsWith('/api/cards/10/why')) {
        return new Response(JSON.stringify(whyResponse), { status: 200 });
      }
      return new Response(JSON.stringify([]), { status: 200 });
    }),
  );
}

function renderPanel(actor: Actor) {
  const qc = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={qc}>
      <CardPanel
        cardId={10}
        actor={actor}
        roles={[]}
        onClose={() => {}}
        onSelectCard={() => {}}
        onError={() => {}}
      />
    </QueryClientProvider>,
  );
}

describe('CardPanel permissions and markdown', () => {
  beforeEach(() => {
    setStoredToken('test-token');
    stubApiFetch();
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t02_card_panel_shows_validate_to_user_and_not_to_agent', async () => {
    renderPanel({ type: 'human' });
    const validateBtn = await screen.findByRole('button', { name: 'Validate' });
    expect(validateBtn).toBeTruthy();

    // Verify Markdown renders safely without raw <script> tag, javascript: link, or <img> tag.
    expect(document.querySelector('script')).toBeNull();
    expect(document.querySelector('img')).toBeNull();
    const strong = screen.getByText('Ready');
    expect(strong.tagName.toLowerCase()).toBe('strong');
    const badLink = screen.getByText('bad') as HTMLAnchorElement;
    expect(badLink.getAttribute('href') ?? '').toBe('');
    const imgAsLink = screen.getByText('suivi') as HTMLAnchorElement;
    expect(imgAsLink.tagName.toLowerCase()).toBe('a');
    expect(imgAsLink.getAttribute('href')).toBe('http://127.0.0.1:9999/pixel.png?secret=exfil');

    cleanup();

    const agentActor: Actor = {
      type: 'agent',
      role: 'worker',
      instance: 1,
      run: 3,
      card: 10,
      kind: 'work',
      harness: 'claude-code',
    };
    renderPanel(agentActor);
    await screen.findByRole('heading', { name: 'Approved card' });
    expect(screen.queryByRole('button', { name: 'Validate' })).toBeNull();
  });

  it('t02b_ask_request_decision_collects_options', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.endsWith('/api/cards/10')) {
        return new Response(JSON.stringify(approvedDetail), { status: 200 });
      }
      if (url.endsWith('/api/cards/10/why')) {
        return new Response(JSON.stringify(whyResponse), { status: 200 });
      }
      if (url.endsWith('/api/cards/10/requests') && init?.method === 'POST') {
        return new Response(
          JSON.stringify({
            id: 50,
            card_id: 10,
            run_id: null,
            kind: 'decision',
            text: 'Pick one',
            options: ['Opt A', 'Opt B'],
            asked_by: 'user',
            asked_at: 1_700_000_000_000,
            answered_by: null,
            answered_at: null,
            answer: null,
            withdrawn_at: null,
          }),
          { status: 201 },
        );
      }
      return new Response(JSON.stringify([]), { status: 200 });
    });
    vi.stubGlobal('fetch', fetchMock);

    renderPanel({ type: 'human' });
    fireEvent.click(await screen.findByRole('button', { name: 'Ask request' }));
    fireEvent.change(screen.getByPlaceholderText('What do you need from the user?'), {
      target: { value: 'Pick one' },
    });
    fireEvent.change(screen.getByPlaceholderText('Option 1'), {
      target: { value: 'Opt A' },
    });
    fireEvent.change(screen.getByPlaceholderText('Option 2'), {
      target: { value: 'Opt B' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Send request' }));

    await waitFor(() => {
      const post = fetchMock.mock.calls.find(
        ([u, i]) => String(u).endsWith('/api/cards/10/requests') && i?.method === 'POST',
      );
      expect(post).toBeTruthy();
      const body = JSON.parse(String(post?.[1]?.body));
      expect(body.kind).toBe('decision');
      expect(body.options).toEqual(['Opt A', 'Opt B']);
    });
  });
});
