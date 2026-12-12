import type { Logbook, Span } from "../../api/types";

export interface Bar {
  run: number;
  card: number;
  kind: "work" | "review" | "merge";
  /** Where the bar starts and how long it is, as a share (0..1) of the window. */
  left: number;
  width: number;
  state: "running" | "succeeded" | "failed" | "stopped";
}

export interface Row {
  who: string;
  /** Milliseconds of the window the row was at work. */
  busy: number;
  bars: Bar[];
}

function stateOf(span: Span): Bar["state"] {
  if (span.outcome) return span.outcome;
  return span.end == null ? "running" : "succeeded";
}

/** One row per « who », busiest first; the drawing's numbers are shares of the window, so a test reads them. */
export function rows(logbook: Logbook, now: number): Row[] {
  const length = logbook.to - logbook.from;
  if (length <= 0) return [];
  const byWho = new Map<string, Row>();
  for (const span of logbook.spans) {
    const start = Math.min(Math.max(span.start, logbook.from), logbook.to);
    const end = Math.min(Math.max(span.end ?? now, start), logbook.to);
    const row = byWho.get(span.who) ?? { who: span.who, busy: 0, bars: [] };
    row.busy += end - start;
    row.bars.push({
      run: span.run,
      card: span.card,
      kind: span.kind,
      left: (start - logbook.from) / length,
      width: (end - start) / length,
      state: stateOf(span),
    });
    byWho.set(span.who, row);
  }
  return [...byWho.values()].sort(
    (a, b) => b.busy - a.busy || a.who.localeCompare(b.who),
  );
}

/** A mark's position in the window, 0..1. */
export function place(at: number, logbook: Logbook): number {
  const length = logbook.to - logbook.from;
  if (length <= 0) return 0;
  return Math.min(Math.max((at - logbook.from) / length, 0), 1);
}
