import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useModalDialog } from './dialog';

interface Props {
  name: string;
  onClose: () => void;
  busy?: boolean;
  sent?: boolean;
}

function Window({ name, onClose, busy = false, sent = false }: Props) {
  const dialogRef = useModalDialog(true, onClose);
  return (
    <div ref={dialogRef} role="dialog" aria-label={name}>
      {sent ? null : (
        <button type="button" disabled={busy}>
          {`send ${name}`}
        </button>
      )}
    </div>
  );
}

/** Lets the observer of the window see what changed. */
const seen = () => act(async () => {});

describe('a window and the keyboard', () => {
  afterEach(cleanup);

  it('t05_a_button_that_goes_off_while_it_sends_gives_the_focus_to_the_window', async () => {
    const view = render(<Window name="one" onClose={() => {}} />);
    screen.getByRole('button').focus();
    view.rerender(<Window name="one" onClose={() => {}} busy />);
    await seen();
    expect(document.activeElement).toBe(screen.getByRole('dialog'));
  });

  it('t05_a_button_that_goes_away_without_an_event_gives_the_focus_to_the_window', async () => {
    // Chromium and jsdom say it with a `focusout`, not every browser does: here nobody hears one.
    const silent = (event: Event) => event.stopImmediatePropagation();
    document.addEventListener('focusout', silent, true);
    const view = render(<Window name="one" onClose={() => {}} />);
    screen.getByRole('button').focus();
    view.rerender(<Window name="one" onClose={() => {}} sent />);
    await seen();
    document.removeEventListener('focusout', silent, true);
    expect(document.activeElement).toBe(screen.getByRole('dialog'));
  });

  it('t05_a_focus_put_outside_on_purpose_is_not_taken_back', async () => {
    const outside = document.createElement('button');
    document.body.append(outside);
    const view = render(<Window name="one" onClose={() => {}} />);
    // The button of a message drawn above the window, while the window goes on changing.
    outside.focus();
    view.rerender(<Window name="one" onClose={() => {}} busy />);
    await seen();
    expect(document.activeElement).toBe(outside);
    outside.remove();
  });

  it('t05_escape_is_heard_by_the_window_on_top_alone_whatever_has_the_focus', () => {
    const [under, over, menu] = [vi.fn(), vi.fn(), vi.fn()];
    document.addEventListener('keydown', menu);
    const both = (top: boolean) => (
      <>
        <Window name="under" onClose={under} />
        {top ? <Window name="over" onClose={over} /> : null}
      </>
    );
    const view = render(both(true));
    (document.activeElement as HTMLElement).blur();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect([under, over, menu].map((heard) => heard.mock.calls.length)).toEqual([0, 1, 0]);

    view.rerender(both(false));
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect([under, over, menu].map((heard) => heard.mock.calls.length)).toEqual([1, 1, 0]);
    view.unmount();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect([under, over, menu].map((heard) => heard.mock.calls.length)).toEqual([1, 1, 1]);
    document.removeEventListener('keydown', menu);
  });
});
