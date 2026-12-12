/**
 * The theme's stub (C21): C25 fills it. Today it keeps the light look unless the browser's copy of the mode
 * says `dark`; the setting `ui.theme` and the clock are not read yet.
 */
export type ThemeMode = 'auto' | 'light' | 'dark';

/** The browser's copy of the user's choice, read before the first paint. */
export const THEME_KEY = 'wzdr.theme';
/** An ISO date that replaces the system clock, so that a suite never depends on the hour it runs at. */
export const CLOCK_KEY = 'wzdr.clock';

function isMode(value: unknown): value is ThemeMode {
  return value === 'auto' || value === 'light' || value === 'dark';
}

function stored(): string | null {
  try {
    return window.localStorage.getItem(THEME_KEY);
  } catch {
    return null;
  }
}

function show(mode: ThemeMode): void {
  document.documentElement.dataset.theme = mode === 'dark' ? 'dark' : 'light';
}

/** Sets `data-theme` from the browser's copy; runs before React renders. */
export function startTheme(): void {
  show(stored() === 'dark' ? 'dark' : 'light');
}

export function getThemeMode(): ThemeMode {
  const value = stored();
  return isMode(value) ? value : 'auto';
}

export function setThemeMode(mode: ThemeMode): void {
  try {
    window.localStorage.setItem(THEME_KEY, mode);
  } catch {
    // No storage: the choice lasts as long as the page.
  }
  show(mode);
}

/** Applies the setting `ui.theme` of the server (`null`: not set), as `followServer` does for the language. */
export function followServerTheme(value: string | null, isUser: boolean): void {
  if (isUser && isMode(value)) setThemeMode(value);
}
