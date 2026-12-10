import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, CardDetail, WhyResponse } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { CardPanel } from './CardPanel';

const approvedDetail: CardDetail = {
  id: 10,
  project_id: 1,
  parent_id: null,
  title: 'Approved card',
  description: '**Ready** <script>alert(1)</script> [bad](javascript:alert(1))',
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

    // Verify Markdown renders safely without raw <script> tag or javascript: link.
    expect(document.querySelector('script')).toBeNull();
    const strong = screen.getByText('Ready');
    expect(strong.tagName.toLowerCase()).toBe('strong');
    const badLink = screen.getByText('bad') as HTMLAnchorElement;
    expect(badLink.getAttribute('href') ?? '').toBe('');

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
});
