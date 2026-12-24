import { afterEach, describe, expect, it } from 'vitest';
import type { CardListed, Project } from '../../api/types';
import { foldedLanes, lanesOf, setFolded } from './lanes';

function project(id: number, name: string, over: Partial<Project> = {}): Project {
  return {
    id,
    slug: name.toLowerCase(),
    name,
    repo: `/tmp/${name.toLowerCase()}`,
    main_branch: 'main',
    verify_cmd: null,
    created_at: 1_700_000_000_000,
    archived_at: null,
    description: '',
    status: 'active',
    spec_version: 0,
    builds_on: [],
    used_by: [], merge_mode: 'local',
    ...over,
  };
}

function card(id: number, projectId: number, over: Partial<CardListed> = {}): CardListed {
  return {
    id,
    project_id: projectId,
    parent_id: null,
    title: `Card ${id}`,
    description: '',
    status: 'backlog',
    position: 1024 + id,
    priority: 'medium',
    assignee: null,
    reviewer: null,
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
    ...over,
    stopped: over.stopped ?? false,
  };
}

afterEach(() => {
  window.localStorage.clear();
});

describe('lanesOf', () => {
  it('t01_excludes_archived_and_done_without_open_cards_and_orders_by_name', () => {
    const projects = [
      project(1, 'Zulu'),
      project(2, 'Archived', { archived_at: 1_700_000_000_100 }),
      project(3, 'DoneEmpty', { status: 'done' }),
      project(4, 'DoneDoneCard', { status: 'done' }),
      project(5, 'DoneWithOpen', { status: 'done' }),
      project(6, 'Alpha', { status: 'scoping' }),
    ];
    const cards = [
      card(10, 2, { status: 'todo' }),
      card(11, 4, { status: 'done' }),
      card(12, 5, { status: 'in_progress' }),
    ];

    expect(lanesOf(projects, cards).map((p) => p.name)).toEqual([
      'Alpha',
      'DoneWithOpen',
      'Zulu',
    ]);
  });

  it('t01_persists_folded_lanes_in_local_storage', () => {
    expect([...foldedLanes()]).toEqual([]);
    setFolded(2, true);
    setFolded(5, true);
    expect([...foldedLanes()].sort((a, b) => a - b)).toEqual([2, 5]);
    setFolded(2, false);
    expect([...foldedLanes()]).toEqual([5]);
  });
});
