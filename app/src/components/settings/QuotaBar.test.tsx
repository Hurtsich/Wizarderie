import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { QuotaWindow } from '../../api/types';
import { setLocale } from '../../i18n';
import { QuotaBar } from './QuotaBar';

beforeEach(() => {
  setLocale('en');
});

afterEach(() => {
  cleanup();
});

const NOW = 1_700_000_000_000;

function makeWindow(overrides: Partial<QuotaWindow> = {}): QuotaWindow {
  return {
    harness: 'claude-code',
    name: 'five_hour',
    label: '5-hour window',
    used: 0.42,
    status: 'allowed',
    reset_at: NOW + 38 * 60_000,
    read_at: NOW - 120_000,
    source: 'status',
    ...overrides,
  };
}

describe('QuotaBar', () => {
  it('t04_renders_share_bar_and_reset_in_38_minutes', () => {
    render(<QuotaBar window={makeWindow()} now={NOW} />);

    expect(screen.getByText('5-hour window')).toBeTruthy();
    expect(screen.getByText('42 %')).toBeTruthy();
    const bar = screen.getByRole('progressbar');
    expect(bar.getAttribute('aria-valuenow')).toBe('42');
    expect(screen.getByText('resets in 38 min')).toBeTruthy();
  });

  it('t04_omits_bar_when_share_is_missing', () => {
    render(
      <QuotaBar
        window={makeWindow({
          label: null,
          name: 'seven_day',
          used: null,
          status: 'allowed',
          reset_at: NOW + 3_600_000,
        })}
        now={NOW}
      />,
    );

    expect(screen.getByText('7 days')).toBeTruthy();
    expect(screen.queryByRole('progressbar')).toBeNull();
    expect(screen.getByText('resets in 1 h')).toBeTruthy();

    // A name the page knows is said in the page's own language.
    setLocale('fr');
    cleanup();
    render(
      <QuotaBar
        window={makeWindow({ label: null, name: 'five_hour', used: null })}
        now={NOW}
      />,
    );
    expect(screen.getByText('5 heures')).toBeTruthy();
    setLocale('en');
  });

  it('t04_shows_rejected_status_in_words_and_reading_two_hours_ago', () => {
    render(
      <QuotaBar
        window={makeWindow({
          status: 'rejected',
          read_at: NOW - 2 * 3_600_000,
        })}
        now={NOW}
      />,
    );

    expect(screen.getByText('Rejected')).toBeTruthy();
    expect(screen.getByText('read 2 h ago')).toBeTruthy();
  });
});
