import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../../shell/browser';
import { Notes } from './Notes';

const project = {
  id: 1,
  slug: 'demo',
  name: 'Demo',
  repo: '',
  main_branch: 'main',
  created_at: 1,
  description: '',
  status: 'active',
  spec_version: 0,
  builds_on: [],
  used_by: [],
};

describe('Notes', () => {
  let notes: { id: number; text: string }[];
  let calls: { url: string; method: string; body: unknown }[];

  beforeEach(() => {
    setStoredToken('user-token');
    notes = [{ id: 5, text: 'Fix the thing\nand more' }];
    calls = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        if (method !== 'GET') {
          calls.push({
            url,
            method,
            body: init?.body ? JSON.parse(init.body as string) : null,
          });
          if (url.endsWith('/card')) notes = [];
          if (url.endsWith('/api/notes'))
            notes.push({
              id: 6,
              text: (calls.at(-1)?.body as { text: string }).text,
            });
          return new Response(JSON.stringify({}), { status: 200 });
        }
        if (url.includes('/api/projects'))
          return new Response(JSON.stringify([project]), { status: 200 });
        return new Response(JSON.stringify(notes), { status: 200 });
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
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Notes />
      </QueryClientProvider>,
    );
  }

  it('t03_enter_adds_a_note_and_an_empty_one_is_not_sent', async () => {
    show();
    const field = await screen.findByLabelText('New note');
    fireEvent.keyDown(field, { key: 'Enter' });
    fireEvent.change(field, { target: { value: '   ' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    expect(calls).toEqual([]);
    fireEvent.change(field, { target: { value: 'A new thought' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0].url).toContain('/api/notes');
    expect(calls[0].body).toEqual({ text: 'A new thought' });
    await waitFor(() => expect((field as HTMLInputElement).value).toBe(''));
  });

  it('t03_make_a_card_asks_a_project_sends_it_and_the_note_leaves', async () => {
    show();
    fireEvent.click(await screen.findByRole('button', { name: 'Make a card' }));
    const title = screen.getByLabelText('Card title') as HTMLInputElement;
    expect(title.value).toBe('Fix the thing');
    await screen.findByRole('option', { name: 'Demo' });
    fireEvent.click(screen.getByRole('button', { name: 'Create the card' }));
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0].url).toContain('/api/notes/5/card');
    expect(calls[0].body).toEqual({ project: 'demo', title: 'Fix the thing' });
    await waitFor(() => expect(screen.queryByText(/Fix the thing/)).toBeNull());
  });
});
