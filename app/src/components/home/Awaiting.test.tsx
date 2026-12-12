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
import { setStoredToken } from "../../shell/browser";
import { Awaiting } from "./Awaiting";

describe("Awaiting", () => {
  beforeEach(() => setStoredToken("user-token"));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("t02_clicking_a_mention_marks_that_cards_mentions_read", async () => {
    const fetchMock = vi.fn(
      async () => new Response(JSON.stringify({ read: 1 }), { status: 200 }),
    );
    vi.stubGlobal("fetch", fetchMock);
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
            author: "lead",
            card_id: 42,
            comment_id: 3,
            created_at: 1,
            excerpt: "look here",
          },
        ],
      },
    } as never;
    render(
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <Awaiting home={home} />
        </MemoryRouter>
      </QueryClientProvider>,
    );
    fireEvent.click(screen.getByText(/look here/));
    await waitFor(() => expect(fetchMock).toHaveBeenCalled());
    const [url, init] = fetchMock.mock.calls[0] as unknown as [
      string,
      RequestInit,
    ];
    expect(url).toContain("/api/mentions/read");
    expect(init.method).toBe("POST");
    expect(JSON.parse(init.body as string)).toEqual({ card: 42 });
  });
});
