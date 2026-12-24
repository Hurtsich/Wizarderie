import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, RequestShown } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { RequestPage } from './RequestPage';

/** The request of the plan's §7.1, as the form of the source file states it. */
const decision: RequestShown = {
  agent_applies: false,
  id: 7,
  card_id: 3,
  kind: 'decision',
  text: 'Which width for the tile’s glyph?',
  form: {
    context: 'The glyph is cut at 11 mm today. Two prints came back hard to read at arm’s length.',
    options: [
      {
        id: 'keep',
        label: 'Keep 11 mm',
        implies: 'nothing changes',
        pros: ['no reprint'],
        cons: ['still hard to read'],
        recommended: false,
      },
      {
        id: 'wider',
        label: 'Go to 12 mm',
        implies: 'the twelve tiles are printed again',
        pros: ['reads at arm’s length'],
        cons: ['three hours of printing'],
        recommended: true,
      },
    ],
    why: 'The reprint is cheap and the complaint came twice.',
    fields: [{ id: 'by_when', label: 'Needed by', kind: { type: 'text' }, required: false }],
    links: [{ text: 'the two prints', url: 'https://example.org/prints' }],
  },
  asked_by: 'worker-1',
  run_id: 3,
  asked_at: 1_700_000_000_000,
};

const user: Actor = { type: 'human' };
const lead: Actor = { type: 'lead' };

let current: RequestShown | null = decision;
let answerReply: (() => Response) | null = null;
const sent: unknown[] = [];

function page(actor: Actor, at = '/requests/7') {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[at]}>
        <Routes>
          <Route path="/" element={<p>the home page</p>} />
          <Route path="/requests/:id" element={<RequestPage actor={actor} />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  setStoredToken('test-token');
  current = decision;
  answerReply = null;
  sent.length = 0;
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.endsWith('/api/requests/7/answer') && init?.method === 'POST') {
        sent.push(JSON.parse(String(init.body)));
        if (answerReply) return answerReply();
        return new Response(JSON.stringify(current), { status: 200 });
      }
      if (url.endsWith('/api/requests/7')) {
        return new Response(JSON.stringify(current), { status: 200 });
      }
      if (url.includes('/api/requests/')) {
        return new Response(JSON.stringify({ error: { status: 404, code: 'not_found', message: 'no such request' } }), {
          status: 404,
        });
      }
      return new Response(JSON.stringify([]), { status: 200 });
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('the request’s page', () => {
  it('t04_shows_the_recommended_option_first_in_words_and_the_form_of_three_radios_and_the_field', async () => {
    const { container } = page(user);
    await screen.findByRole('heading', { name: 'Which width for the tile’s glyph?' });

    const blocks = [...container.querySelectorAll('[data-option-id]')];
    expect(blocks.map((b) => b.getAttribute('data-option-id'))).toEqual(['wider', 'keep']);
    const first = blocks[0] as HTMLElement;
    expect(first.textContent).toContain('Recommended');
    expect(first.textContent).toContain('the twelve tiles are printed again');
    expect(first.textContent).toContain('reads at arm’s length');
    expect(first.textContent).toContain('three hours of printing');
    expect((blocks[1] as HTMLElement).textContent).not.toContain('Recommended');
    expect(screen.getByText(/The reprint is cheap and the complaint came twice/)).toBeTruthy();
    expect(screen.getByText(/The glyph is cut at 11 mm/)).toBeTruthy();

    const link = screen.getByRole('link', { name: 'the two prints' });
    expect(link.getAttribute('target')).toBe('_blank');
    expect(link.getAttribute('rel')).toBe('noreferrer noopener');

    expect(screen.getAllByRole('radio')).toHaveLength(3);
    expect(screen.getByRole('radio', { name: 'None of these' })).toBeTruthy();
    expect(screen.getByLabelText('Needed by')).toBeTruthy();
  });

  it('t05_a_request_with_an_empty_form_shows_the_question_and_the_two_verdicts_and_no_empty_heading', async () => {
    current = { ...decision, kind: 'validation', text: 'Is the new palette fine?', form: {} };
    const { container } = page(user);
    await screen.findByRole('heading', { name: 'Is the new palette fine?' });
    expect(screen.getAllByRole('radio').map((r) => (r as HTMLInputElement).value)).toEqual(['approved', 'changes']);
    // Only the question's and the form's headings: no « Context », « Options », « Steps » with nothing under it.
    const headings = [...container.querySelectorAll('h2, h3')].map((h) => h.textContent);
    expect(headings).toEqual(['Is the new palette fine?', 'Your answer']);
  });

  it('t06_a_400_is_shown_under_the_form_and_the_draft_is_kept', async () => {
    answerReply = () =>
      new Response(
        JSON.stringify({ error: { status: 400, code: 'invalid', message: 'the field `by_when` is required' } }),
        { status: 400 },
      );
    page(user);
    fireEvent.click(await screen.findByRole('radio', { name: /Go to 12 mm/ }));
    fireEvent.change(screen.getByLabelText('Needed by'), { target: { value: 'Friday' } });
    fireEvent.click(screen.getByRole('button', { name: 'Submit answer' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe('the field `by_when` is required');
    expect(sent).toEqual([{ choice: 'wider', values: { by_when: 'Friday' } }]);
    expect((screen.getByRole('radio', { name: /Go to 12 mm/ }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByLabelText('Needed by') as HTMLInputElement).value).toBe('Friday');
  });

  it('t08_a_script_and_a_javascript_link_in_the_context_render_neither', async () => {
    current = {
      ...decision,
      form: {
        ...decision.form,
        context: '<script>window.hacked = 1</script>\n\n[bad](javascript:alert(1)) and **ok**',
        links: [{ text: 'worse', url: 'javascript:alert(2)' }],
      },
    };
    const { container } = page(user);
    await screen.findByText('ok');
    expect(container.querySelector('script')).toBeNull();
    expect(screen.getByText('bad').getAttribute('href') ?? '').toBe('');
    // A link of the form that is not http or https is its words alone.
    expect(screen.getByText('worse').tagName.toLowerCase()).toBe('span');
    expect(container.querySelector('a[href^="javascript"]')).toBeNull();
  });

  it('t11_the_lead_sees_no_form_and_marks_the_answer_applied', async () => {
    current = { ...decision, answer: { choice: 'wider' }, answered_by: 'user', answered_at: 1_700_000_100_000 };
    page(lead);
    await screen.findByText('Choice:');
    expect(screen.queryByRole('radio')).toBeNull();
    expect(screen.getByRole('button', { name: 'Mark applied' })).toBeTruthy();
  });

  it('t11c_an_answer_an_agent_will_apply_is_not_offered_to_be_marked', async () => {
    current = {
      ...decision,
      answer: { choice: 'wider' },
      answered_by: 'user',
      answered_at: 1_700_000_100_000,
      agent_applies: true,
    };
    for (const actor of [user, lead]) {
      page(actor);
      await screen.findByText('Choice:');
      expect(screen.queryByRole('button', { name: 'Mark applied' })).toBeNull();
      expect(screen.queryByPlaceholderText('What was done (optional)')).toBeNull();
      cleanup();
    }
  });

  it('t11b_an_open_request_waits_for_the_user_who_alone_has_the_form', async () => {
    page(lead);
    await screen.findByText('Waiting for the user to answer.');
    expect(screen.queryByRole('radio')).toBeNull();
    // Whoever may withdraw sees the button.
    expect(screen.getByRole('button', { name: 'Withdraw' })).toBeTruthy();
  });

  it('t13_an_id_that_is_no_request_shows_a_sentence_and_a_link_home', async () => {
    page(user, '/requests/99');
    expect((await screen.findByText(/There is no request 99/)).textContent).toContain('Back to the home page');
    expect(screen.getByRole('link', { name: 'Back to the home page' }).getAttribute('href')).toBe('/');
    cleanup();
    page(user, '/requests/abc');
    await waitFor(() => expect(screen.getByText(/There is no request abc/)).toBeTruthy());
  });
});
