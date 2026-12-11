import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { Card, Run, WhyResponse } from '../api/types';
import { CardTile } from './CardTile';
import { WhyLine } from './WhyLine';

afterEach(() => {
  cleanup();
});

function baseCard(overrides: Partial<Card> = {}): Card {
  return {
    id: 7,
    project_id: 1,
    parent_id: null,
    title: 'Wire board UI',
    description: '',
    status: 'in_progress',
    position: 1024,
    priority: 'high',
    assignee: 'worker',
    reviewer: 'qc',
    review_state: null,
    reviewed_by: null,
    reviewed_harness: null,
    approved_sha: null,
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
    ...overrides,
  };
}

describe('CardTile and WhyLine', () => {
  it('t01_card_tile_shows_badges_and_why_line_prints_sentence', () => {
    const runningRun: Run = {
      id: 12,
      card_id: 7,
      kind: 'work',
      role: 'worker',
      instance: 1,
      harness: 'claude-code',
      entry_seq: 1,
      session: null,
      resumed_from: null,
      sandboxed: true,
      trial: false,
      started_at: 1_700_000_000_000,
      ended_at: null,
      outcome: null,
      cause: null,
      note: null,
      reset_at: null,
      head_sha: null,
      usage: {
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        cost_usd: null,
      },
    };

    const card = baseCard({
      priority: 'urgent',
      assignee: 'worker',
      review_state: 'approved',
      proposal: 'open',
      merged_sha: 'abc1234',
      merged_at: 1_700_000_100_000,
      returned_cause: 'verify_failed',
      frozen: {
        by: 'lead',
        reason: 'Waiting on #5',
        since: 1_700_000_050_000,
        until_cards: [5],
        until_request: null,
      },
    });

    const { container } = render(
      <CardTile card={card} runningRun={runningRun} onSelect={() => {}} />,
    );

    expect(container.querySelector('[data-badge="priority"]')?.textContent).toBe('Urgent');
    expect(container.querySelector('[data-badge="assignee"]')?.textContent).toBe('worker');
    expect(container.querySelector('[data-badge="running"]')?.textContent).toContain('worker-1');
    const frozenBadge = container.querySelector('[data-badge="frozen"]');
    expect(frozenBadge?.textContent).toBe('Frozen');
    expect(frozenBadge?.getAttribute('title')).toBe('Waiting on #5');
    expect(container.querySelector('[data-badge="review-state"]')?.textContent).toBe('Approved');
    expect(container.querySelector('[data-badge="proposal"]')?.textContent).toBe('Proposal');
    expect(container.querySelector('[data-badge="merged"]')?.textContent).toBe('Merged');
    expect(container.querySelector('[data-badge="returned"]')?.textContent).toContain("the project's check failed");

    const why: WhyResponse = {
      why: { code: 'frozen', by: 'lead', reason: 'Waiting on #5', until_cards: [5], until_request: null },
      sentence: 'card 7 is frozen by lead: Waiting on #5',
    };
    render(<WhyLine why={why} />);
    expect(screen.getByText('Is frozen by Lead (until card 5): Waiting on #5.')).toBeTruthy();
  });

  it('t01b_card_tile_hides_absent_badges', () => {
    const { container } = render(
      <CardTile
        card={baseCard({ assignee: null })}
        runningRun={null}
        onSelect={() => {}}
      />,
    );
    expect(container.querySelector('[data-badge="assignee"]')).toBeNull();
    expect(container.querySelector('[data-badge="running"]')).toBeNull();
    expect(container.querySelector('[data-badge="frozen"]')).toBeNull();
    expect(container.querySelector('[data-badge="review-state"]')).toBeNull();
    expect(container.querySelector('[data-badge="proposal"]')).toBeNull();
    expect(container.querySelector('[data-badge="merged"]')).toBeNull();
    expect(container.querySelector('[data-badge="returned"]')).toBeNull();
  });
});
