import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../shell/browser';
import { GestureDialog } from './GestureDialog';

const posts: { url: string; body: unknown }[] = [];

function draw(onClose = () => {}) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <GestureDialog card={5} onClose={onClose} />
    </QueryClientProvider>,
  );
}

describe('GestureDialog', () => {
  beforeEach(() => {
    setStoredToken('lead-token');
    posts.length = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        if (init?.method === 'POST') {
          posts.push({ url: new URL(String(input)).pathname, body: JSON.parse(String(init.body)) });
          return new Response(JSON.stringify({ id: 9 }), { status: 201 });
        }
        return new Response(JSON.stringify([]), { status: 200 });
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t03_an_empty_title_or_description_disables_the_button', () => {
    draw();
    const send = screen.getByRole('button', { name: 'Ask' }) as HTMLButtonElement;
    const title = screen.getByLabelText('What the user does');
    const description = screen.getByLabelText('Why, the exact commands, how to undo');
    expect(send.disabled).toBe(true);
    fireEvent.change(title, { target: { value: 'Log in' } });
    expect(send.disabled).toBe(true);
    fireEvent.change(description, { target: { value: '   ' } });
    expect(send.disabled).toBe(true);
    fireEvent.change(description, { target: { value: 'Run it' } });
    expect(send.disabled).toBe(false);
    fireEvent.change(title, { target: { value: ' ' } });
    expect(send.disabled).toBe(true);
  });

  it('t03_sending_posts_title_description_and_freeze_then_closes', async () => {
    const onClose = vi.fn();
    draw(onClose);
    fireEvent.change(screen.getByLabelText('What the user does'), {
      target: { value: ' Log in ' },
    });
    fireEvent.change(screen.getByLabelText('Why, the exact commands, how to undo'), {
      target: { value: 'Run it' },
    });
    fireEvent.click(screen.getByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: 'Ask' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(posts).toEqual([
      {
        url: '/api/cards/5/gestures',
        body: { title: 'Log in', description: 'Run it', freeze: false },
      },
    ]);
  });
});

describe('GestureDialog keyboard', () => {
  it('t03_the_focus_lands_in_the_title_and_escape_closes', () => {
    const onClose = vi.fn();
    draw(onClose);
    const title = screen.getByLabelText('What the user does');
    expect(document.activeElement).toBe(title);
    fireEvent.keyDown(title, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
