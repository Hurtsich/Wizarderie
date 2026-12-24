import type { CardListed, Project } from '../../api/types';

export const FOLDED_LANES_KEY = 'wzdr.lanes.folded';

/**
 * Projects shown as lanes on the board, ordered by name:
 * every non-archived project except a `done` project with no open card.
 */
export function lanesOf(projects: Project[], cards: CardListed[]): Project[] {
  const openProjects = new Set<number>();
  for (const card of cards) {
    if (!card.archived_at && card.status !== 'done') {
      openProjects.add(card.project_id);
    }
  }
  return projects
    .filter((project) => {
      if (project.archived_at) return false;
      if (project.status === 'done' && !openProjects.has(project.id)) return false;
      return true;
    })
    .sort((a, b) => a.name.localeCompare(b.name) || a.id - b.id);
}

/** Reads the set of folded project ids from `localStorage`. */
export function foldedLanes(): Set<number> {
  try {
    const raw = window.localStorage.getItem(FOLDED_LANES_KEY);
    if (!raw) return new Set();
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return new Set();
    return new Set(parsed.filter((id): id is number => typeof id === 'number' && Number.isInteger(id)));
  } catch {
    return new Set();
  }
}

/** Persists a project's folded state in `localStorage`. */
export function setFolded(id: number, folded: boolean): void {
  const next = foldedLanes();
  if (folded) next.add(id);
  else next.delete(id);
  try {
    window.localStorage.setItem(FOLDED_LANES_KEY, JSON.stringify([...next]));
  } catch {
    // Storage may be unavailable or full: ignore without breaking the board.
  }
}
