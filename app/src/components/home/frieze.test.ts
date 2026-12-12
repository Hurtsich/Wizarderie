import { describe, expect, it } from "vitest";
import type { Logbook, Span } from "../../api/types";
import { place, rows } from "./frieze";

const HOUR = 3_600_000;
const FROM = 1_700_000_000_000;
const to = FROM + 24 * HOUR;

function span(over: Partial<Span>): Span {
  return {
    run: 1,
    card: 1,
    kind: "work",
    who: "worker-1",
    start: FROM,
    end: FROM + 12 * HOUR,
    outcome: "succeeded",
    cause: null,
    ...over,
  };
}

function book(spans: Span[]): Logbook {
  return { from: FROM, to, spans, marks: [], truncated: false };
}

describe("frieze", () => {
  it("t04_a_run_of_the_first_half_is_a_bar_of_half_the_window", () => {
    const [row] = rows(book([span({})]), to);
    expect(row.bars[0].left).toBe(0);
    expect(row.bars[0].width).toBe(0.5);
  });

  it("t04_a_run_that_started_before_the_window_starts_at_zero", () => {
    const [row] = rows(
      book([span({ start: FROM - 5 * HOUR, end: FROM + 6 * HOUR })]),
      to,
    );
    expect(row.bars[0].left).toBe(0);
    expect(row.bars[0].width).toBe(0.25);
  });

  it("t04_a_running_one_ends_at_now", () => {
    const now = FROM + 18 * HOUR;
    const [row] = rows(
      book([span({ start: FROM + 12 * HOUR, end: null, outcome: null })]),
      now,
    );
    expect(row.bars[0].left).toBe(0.5);
    expect(row.bars[0].width).toBe(0.25);
    expect(row.bars[0].state).toBe("running");
  });

  it("t04_rows_are_ordered_by_busy_time_and_a_failed_run_keeps_its_state", () => {
    const list = rows(
      book([
        span({ run: 1, who: "short", end: FROM + HOUR }),
        span({ run: 2, who: "long", end: FROM + 10 * HOUR }),
        span({
          run: 3,
          who: "long",
          start: FROM + 11 * HOUR,
          end: FROM + 12 * HOUR,
          outcome: "failed",
        }),
      ]),
      to,
    );
    expect(list.map((r) => r.who)).toEqual(["long", "short"]);
    expect(list[0].bars.map((b) => b.state)).toEqual(["succeeded", "failed"]);
  });

  it("t04_a_mark_is_placed_in_the_window_and_kept_inside_it", () => {
    const b = book([]);
    expect(place(FROM + 12 * HOUR, b)).toBe(0.5);
    expect(place(FROM - HOUR, b)).toBe(0);
    expect(place(to + HOUR, b)).toBe(1);
  });
});
