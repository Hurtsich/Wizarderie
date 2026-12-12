import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Logbook as LogbookData } from "../../api/types";
import { setStoredToken } from "../../shell/browser";
import { Logbook } from "./Logbook";

const HOUR = 3_600_000;
const book = (truncated: boolean): LogbookData => ({
  from: 1_700_000_000_000,
  to: 1_700_000_000_000 + 24 * HOUR,
  truncated,
  marks: [],
  spans: [
    {
      run: 1,
      card: 9,
      kind: "work",
      who: "worker-1",
      start: 1_700_000_000_000,
      end: 1_700_000_000_000 + HOUR,
      outcome: "failed",
      cause: "timeout",
    },
  ],
});

describe("Logbook", () => {
  let asked: string[];
  let truncated: boolean;
  beforeEach(() => {
    setStoredToken("user-token");
    window.localStorage.removeItem("wzdr.logbook");
    asked = [];
    truncated = false;
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL) => {
        asked.push(String(input));
        return new Response(JSON.stringify(book(truncated)), { status: 200 });
      }),
    );
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  function show() {
    render(
      <QueryClientProvider
        client={
          new QueryClient({ defaultOptions: { queries: { retry: false } } })
        }
      >
        <MemoryRouter>
          <Logbook />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  }

  it("t05_the_three_buttons_ask_the_three_windows_and_the_choice_is_kept", async () => {
    show();
    await waitFor(() =>
      expect(asked.some((u) => u.endsWith("hours=24"))).toBe(true),
    );
    fireEvent.click(screen.getByRole("button", { name: "12 h" }));
    await waitFor(() =>
      expect(asked.some((u) => u.endsWith("hours=12"))).toBe(true),
    );
    fireEvent.click(screen.getByRole("button", { name: "72 h" }));
    await waitFor(() =>
      expect(asked.some((u) => u.endsWith("hours=72"))).toBe(true),
    );
    expect(window.localStorage.getItem("wzdr.logbook")).toBe("72");
  });

  it("t05_a_failed_bar_carries_its_word_and_a_truncated_window_says_so", async () => {
    truncated = true;
    show();
    const bar = await screen.findByRole("link", { name: /failed/ });
    expect(bar.textContent).toContain("failed");
    expect(
      bar.closest("[data-bar-state]")?.getAttribute("data-bar-state"),
    ).toBe("failed");
    expect(screen.getByText(/more than it can show/)).toBeTruthy();
  });
});
