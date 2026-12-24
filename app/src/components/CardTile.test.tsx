import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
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
      <QueryClientProvider client={new QueryClient()}>
        <CardTile card={card} runningRun={runningRun} onSelect={() => {}} />
      </QueryClientProvider>,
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
    expect(screen.getByText('Is frozen by the lead (until card 5): Waiting on #5.')).toBeTruthy();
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

  it('t01_a_gesture_tile_has_its_badge_and_a_link_to_the_asking_card', () => {
    const opened: number[] = [];
    render(<CardTile card={baseCard({ gesture_for: 3 })} onSelect={(id) => opened.push(id)} />);
    expect(document.querySelector('[data-badge="gesture"]')?.getAttribute('title')).toBe(
      'Asked from card #3',
    );
    fireEvent.click(screen.getByRole('button', { name: 'Asked from card #3' }));
    expect(opened).toEqual([3]);
  });

  it('t01_an_ordinary_tile_has_no_gesture_badge', () => {
    render(<CardTile card={baseCard()} onSelect={() => {}} />);
    expect(document.querySelector('[data-badge="gesture"]')).toBeNull();
    expect(document.querySelector('[data-gesture-origin]')).toBeNull();
  });

  it('t03_a_card_that_names_a_repository_shows_its_label_and_one_that_names_none_does_not', () => {
    const { container, rerender } = render(<CardTile card={baseCard({ repo: 'api' })} onSelect={() => {}} />);
    expect(container.querySelector('[data-badge="repo"]')?.textContent).toBe('api');
    rerender(<CardTile card={baseCard({ repo: null })} onSelect={() => {}} />);
    expect(container.querySelector('[data-badge="repo"]')).toBeNull();
    rerender(<CardTile card={baseCard()} onSelect={() => {}} />);
    expect(container.querySelector('[data-badge="repo"]')).toBeNull();
  });
});

describe('CardTile, a pull request', () => {
  const url = 'https://forge.invalid/owner/repo/pull/12';
  const shown = (card: Partial<Card>, pullRequestConflict = false) =>
    render(
      <CardTile card={baseCard(card)} pullRequestConflict={pullRequestConflict} onSelect={() => {}} />,
    ).container.querySelector('a[data-badge="pull-request"]');

  it('t02_a_card_with_a_pull_request_shows_a_link_that_opens_outside', () => {
    const link = shown({ status: 'done', pull_request: url });
    expect(link?.getAttribute('href')).toBe(url);
    expect(link?.getAttribute('target')).toBe('_blank');
    expect(link?.textContent).toContain('Waits for its pull request');
    expect(link?.getAttribute('data-pull-request-conflict')).toBeNull();
    cleanup();
    const conflict = shown({ status: 'done', pull_request: url }, true);
    expect(conflict?.textContent).toContain('Pull request in conflict');
    expect(conflict?.getAttribute('data-pull-request-conflict')).toBe('true');
    cleanup();
    const merged = shown({ status: 'done', pull_request: url, merged_at: 1_700_000_000_000 });
    expect(merged?.textContent).not.toContain('Waits');
    cleanup();
    expect(shown({})).toBeNull();
    cleanup();
    expect(shown({ pull_request: 'javascript:alert(1)' })).toBeNull();
  });
});

describe('CardTile, a stopped card', () => {
  it('t05_a_stopped_card_says_so_and_a_running_one_does_not', () => {
    const { container } = render(
      <CardTile card={baseCard()} stopped onSelect={() => {}} />,
    );
    const badge = container.querySelector('[data-badge="stopped"]');
    expect(badge).not.toBeNull();
    expect(badge?.textContent).toContain('Stopped, relaunch it');

    cleanup();
    const running: Run = {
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
      verify: null,
      reset_at: null,
      head_sha: null,
      usage: {
        input_tokens: 0,
        output_tokens: 0,
        cache_read_tokens: 0,
        cache_write_tokens: 0,
        cost_usd: null,
      },
    } as Run;
    const { container: withRun } = render(
      <QueryClientProvider client={new QueryClient()}>
        <CardTile card={baseCard()} stopped runningRun={running} onSelect={() => {}} />
      </QueryClientProvider>,
    );
    // The tile says what is: a run at work is not a card waiting to be relaunched.
    expect(withRun.querySelector('[data-badge="stopped"]')).toBeNull();
    expect(withRun.querySelector('[data-badge="running"]')).not.toBeNull();
  });

  it('t05_a_card_that_is_not_stopped_shows_no_such_badge', () => {
    const { container } = render(<CardTile card={baseCard()} onSelect={() => {}} />);
    expect(container.querySelector('[data-badge="stopped"]')).toBeNull();
  });
});
