import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '../api/client';
import { setLocale } from '../i18n';
import { setThemeMode, THEME_KEY } from '../theme';
import { ThemeSwitch } from './ThemeSwitch';

const mutate = vi.fn();
let failure: Error | null = null;
let settings: { data?: { ui_location?: string | null } } = { data: { ui_location: null } };

vi.mock('../api/hooks', () => ({
  useSettings: () => settings,
  useSetSetting: () => ({
    mutate,
    reset: vi.fn(),
    isPending: false,
    isError: failure !== null,
    error: failure,
  }),
}));

beforeEach(() => {
  setLocale('en');
  window.localStorage.clear();
  mutate.mockReset();
  failure = null;
  settings = { data: { ui_location: null } };
  setThemeMode('auto');
  window.localStorage.clear();
});

afterEach(() => {
  cleanup();
  window.localStorage.clear();
});

describe('ThemeSwitch', () => {
  it('t09_the_users_choice_goes_to_the_setting_and_the_browser', () => {
    render(<ThemeSwitch isUser />);
    fireEvent.click(screen.getByRole('button', { name: 'Dark' }));
    expect(window.localStorage.getItem(THEME_KEY)).toBe('dark');
    expect(document.documentElement.dataset.theme).toBe('dark');
    expect(mutate).toHaveBeenCalledWith({ key: 'ui.theme', value: 'dark' });
    expect(screen.getByRole('button', { name: 'Dark' }).getAttribute('aria-pressed')).toBe('true');
  });

  it('t09_an_agents_choice_stays_in_the_browser_and_it_has_no_place_panel', () => {
    render(<ThemeSwitch isUser={false} />);
    fireEvent.click(screen.getByRole('button', { name: 'Light' }));
    expect(window.localStorage.getItem(THEME_KEY)).toBe('light');
    expect(mutate).not.toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: 'Sun hours (Auto theme)' })).toBeNull();
  });

  it('t09_a_wrong_place_shows_the_servers_sentence', () => {
    failure = new ApiError(400, 'invalid', 'bad value for ui.location: use `<latitude>,<longitude>` in degrees');
    render(<ThemeSwitch isUser />);
    fireEvent.click(screen.getByRole('button', { name: 'Sun hours (Auto theme)' }));
    fireEvent.change(screen.getByLabelText('Latitude, longitude'), { target: { value: '99,0' } });
    fireEvent.submit(screen.getByRole('form', { name: 'Sun hours (Auto theme)' }));
    expect(mutate).toHaveBeenCalledWith({ key: 'ui.location', value: '99,0' }, expect.any(Object));
    expect(screen.getByRole('alert').textContent).toContain('bad value for ui.location');
  });

  it('t09_the_title_in_auto_gives_todays_two_hours', () => {
    act(() => setThemeMode('auto'));
    render(<ThemeSwitch isUser />);
    expect(screen.getByRole('group', { name: 'Theme' }).getAttribute('title')).toMatch(/sunrise 07:00.*sunset (19:00|07:00 PM)/);
  });
});
