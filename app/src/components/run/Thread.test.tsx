import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Entry, Run, Transcript } from '../../api/types';
import { setLocale } from '../../i18n';
import { run } from './run.fixture';
import { Thread } from './Thread';

const HOSTILE = '<script>alert(1)</script>';

const ran = (command: string, over: Partial<Extract<Entry, { kind: 'did' }>> = {}): Entry => ({
  kind: 'did',
  action: { action: 'runs', command, about: null, purpose: null },
  answered: 'ok',
  output: '',
  cut: 0,
  ...over,
});

function show(told: Partial<Transcript>, of: Run = run()) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) =>
      new Response(
        JSON.stringify(
          String(input).includes('/transcript')
            ? { entries: [], earlier: 0, touched: [], ...told }
            : ['{"type":"assistant","message":{}}'],
        ),
      ),
    ),
  );
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <Thread run={of} />
    </QueryClientProvider>,
  ).container;
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  setLocale('en');
});

describe('Thread', () => {
  it('t02_what_it_said_ran_and_wrote_then_its_end_are_read', async () => {
    const container = show({
      entries: [
        { kind: 'said', text: 'I add the **total** first.' },
        {
          kind: 'did',
          action: { action: 'edits', path: 'src/cart.py' },
          answered: 'ok',
          output: '',
          cut: 0,
        },
        ran('python3 -m unittest\n# again', {
          action: { action: 'runs', command: 'python3 -m unittest\n# again', about: null, purpose: 'tests' },
          answered: 'failed',
          output: 'FAILED (failures=1)',
          cut: 12,
        }),
        { kind: 'turn' },
        { kind: 'trouble', text: 'overloaded' },
      ],
      earlier: 3,
      touched: ['src/cart.py'],
    });
    const thread = await screen.findByRole('group', { name: 'What the run did' });
    await waitFor(() => expect(thread.querySelector('strong')?.textContent).toBe('total'));
    expect(thread.textContent).toContain('Earlier steps, not shown: 3.');
    expect(thread.textContent).toContain('Editssrc/cart.py');
    expect(thread.textContent).toContain('The harness stopped on an error: overloaded');
    expect(thread.textContent).toContain('Files its tools wrote: src/cart.py');
    expect(container.querySelector('[data-thread-end="succeeded"]')?.textContent).toMatch(/^Succeeded at /);

    // The command's answer is folded, and its line says it failed.
    const line = screen.getByRole('button', { name: /Runs the tests/ });
    expect(line.textContent).toBe('Runs the testspython3 -m unittestfailed');
    expect(thread.textContent).not.toContain('FAILED');
    fireEvent.click(line);
    expect([...thread.querySelectorAll('pre')].map((pre) => pre.textContent)).toEqual([
      '$ python3 -m unittest\n# again',
      'FAILED (failures=1)',
    ]);
    expect(thread.textContent).toContain('12 characters were left out in the middle');
  });

  it('t02_the_raw_log_stays_one_click_away', async () => {
    const container = show({ entries: [{ kind: 'said', text: 'Hello' }] });
    await screen.findByText('Hello');
    expect(container.textContent).not.toContain('"type"');
    fireEvent.click(screen.getByRole('button', { name: 'Show the raw log' }));
    await screen.findByText('{"type":"assistant","message":{}}');
    expect(container.textContent).toContain('runs/12/log.jsonl');
    fireEvent.click(screen.getByRole('button', { name: 'Back to the thread' }));
    await screen.findByText('Hello');
  });

  it('t04_a_hostile_output_is_text', async () => {
    const container = show({
      entries: [
        { kind: 'said', text: `${HOSTILE} <img src=x onerror=alert(1)>` },
        ran(`echo '${HOSTILE}'`, { output: `${HOSTILE}\n\u001b]0;title\u0007 \u202eabc` }),
        { kind: 'printed', text: HOSTILE, cut: 0 },
        { kind: 'trouble', text: HOSTILE },
      ],
      touched: [HOSTILE],
    });
    fireEvent.click(await screen.findByRole('button', { name: /^Runs/ }));
    expect(container.querySelector('script, img')).toBeNull();
    // Said, the command folded and whole, its output, printed, the trouble, the file.
    expect(container.textContent?.split(HOSTILE).length).toBe(8);
    // eslint-disable-next-line no-control-regex
    expect(container.textContent).not.toMatch(/[\u001b\u0007\u202e]/);
  });

  it('t03_an_action_under_way_says_so_and_a_dead_one_says_it_got_no_answer', async () => {
    const waits = { entries: [ran('sleep 60', { answered: 'not_yet' })] };
    show(waits, run({ ended_at: null, outcome: null }));
    expect((await screen.findByRole('button', { name: /sleep 60/ })).textContent).toContain('running');
    cleanup();
    show(waits, run({ outcome: 'failed', cause: 'verify_failed' }));
    expect((await screen.findByRole('button', { name: /sleep 60/ })).textContent).toContain('no answer');
    expect(document.querySelector('[data-thread-end="failed"]')?.textContent).toMatch(
      /^Failed at .*: the project's check failed$/,
    );
  });
});
