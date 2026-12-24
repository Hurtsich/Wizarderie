import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Deliverable } from '../../api/types';
import { setStoredToken } from '../../shell/browser';
import { DeliveredFile } from './DeliveredFile';

const file: Deliverable = {
  id: 7,
  project_id: 1,
  card_id: 3,
  run_id: null,
  domain: 'docs',
  element: 'guide',
  file: 'preview.html',
  what: null,
  delivered_by: 'worker-1',
  delivered_at: 1,
  replaced_at: null,
  path: '/data/deliverables/docs/guide/preview.html',
  download: false,
};

function answer(status = 200) {
  const fetch = vi.fn(
    async () =>
      new Response(
        JSON.stringify(
          status === 200
            ? { url: '/api/deliverables/7/file?ticket=once', expires_in_secs: 60 }
            : { error: { code: 'not_found', message: 'gone' } },
        ),
        { status },
      ),
  );
  vi.stubGlobal('fetch', fetch);
  return fetch;
}

const tab = () => ({ opener: window as unknown, location: { replace: vi.fn() }, close: vi.fn() });
const name = () => screen.getByRole('button', { name: 'preview.html' });

describe('DeliveredFile', () => {
  beforeEach(() => setStoredToken('user-token'));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('opens_a_tab_with_no_opener_on_the_address_of_a_ticket', async () => {
    answer();
    const opened = tab();
    const open = vi.spyOn(window, 'open').mockReturnValue(opened as unknown as Window);
    render(<DeliveredFile file={file} />);
    fireEvent.click(name());
    // During the click: a tab opened after an answer is a popup.
    expect(open).toHaveBeenCalledWith('about:blank', '_blank');
    expect(opened.opener).toBeNull();
    await waitFor(() => expect(opened.location.replace).toHaveBeenCalled());
    const address = String(opened.location.replace.mock.calls[0]?.[0]);
    expect(address.endsWith('/api/deliverables/7/file?ticket=once')).toBe(true);
    expect(address).not.toContain('user-token');
  });

  it('closes_the_tab_and_says_why_when_the_file_is_gone', async () => {
    answer(404);
    const opened = tab();
    vi.spyOn(window, 'open').mockReturnValue(opened as unknown as Window);
    render(<DeliveredFile file={file} />);
    fireEvent.click(name());
    expect((await screen.findByRole('alert')).textContent).toBe('gone');
    expect(opened.close).toHaveBeenCalled();
  });

  it('downloads_what_no_tab_shows_without_opening_one', async () => {
    answer();
    const open = vi.spyOn(window, 'open');
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    render(<DeliveredFile file={{ ...file, download: true }} />);
    fireEvent.click(name());
    await waitFor(() => expect(click).toHaveBeenCalled());
    expect(open).not.toHaveBeenCalled();
  });

  it('copies_the_full_path', async () => {
    const writeText = vi.fn(async () => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    render(<DeliveredFile file={file} />);
    fireEvent.click(screen.getByRole('button', { name: 'Copy the path of preview.html' }));
    expect(writeText).toHaveBeenCalledWith(file.path);
    expect(await screen.findByText('Path copied')).toBeTruthy();
  });

  it('offers_nothing_on_a_file_that_is_not_there', () => {
    render(<DeliveredFile file={{ ...file, path: null }} />);
    expect(screen.queryByRole('button')).toBeNull();
    expect(screen.getByText('file not found')).toBeTruthy();
  });
});
