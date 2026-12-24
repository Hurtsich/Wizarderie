import { useSyncExternalStore } from 'react';
import type { Actor } from '../api/types';
import en from './en.json';
import enChanges from './en/changes.json';
import enDeliverables from './en/deliverables.json';
import enDocs from './en/docs.json';
import enHome from './en/home.json';
import enInsights from './en/insights.json';
import enLanes from './en/lanes.json';
import enMine from './en/mine.json';
import enOps from './en/ops.json';
import enProjects from './en/projects.json';
import enRequest from './en/request.json';
import enSettings from './en/settings.json';
import enSetup from './en/setup.json';
import enTheme from './en/theme.json';
import enThread from './en/thread.json';
import fr from './fr.json';
import frChanges from './fr/changes.json';
import frDeliverables from './fr/deliverables.json';
import frDocs from './fr/docs.json';
import frHome from './fr/home.json';
import frInsights from './fr/insights.json';
import frLanes from './fr/lanes.json';
import frMine from './fr/mine.json';
import frOps from './fr/ops.json';
import frProjects from './fr/projects.json';
import frRequest from './fr/request.json';
import frSettings from './fr/settings.json';
import frSetup from './fr/setup.json';
import frTheme from './fr/theme.json';
import frThread from './fr/thread.json';

export type Locale = 'en' | 'fr';

export const LOCALES: readonly Locale[] = ['en', 'fr'];

/** The browser's copy of the choice: the screen that asks for the token has no server to read. */
const STORAGE_KEY = 'wzdr.locale';

/**
 * The catalogue of a language: `<lang>.json` and one file per area of I2's pages (`<lang>/<area>.json`), which a
 * page's card fills alone. `i18n.test.ts` refuses a key written in two of them.
 */
export const CATALOGUE_FILES: Record<Locale, Record<string, Record<string, string>>> = {
  en: {
    base: en,
    home: enHome,
    request: enRequest,
    mine: enMine,
    deliverables: enDeliverables,
    theme: enTheme,
    projects: enProjects,
    lanes: enLanes,
    setup: enSetup,
    docs: enDocs,
    settings: enSettings,
    ops: enOps,
    insights: enInsights,
    changes: enChanges,
    thread: enThread,
  },
  fr: {
    base: fr,
    home: frHome,
    request: frRequest,
    mine: frMine,
    deliverables: frDeliverables,
    theme: frTheme,
    projects: frProjects,
    lanes: frLanes,
    setup: frSetup,
    docs: frDocs,
    settings: frSettings,
    ops: frOps,
    insights: frInsights,
    changes: frChanges,
    thread: frThread,
  },
};

export function mergeCatalogue(files: Record<string, Record<string, string>>): Record<string, string> {
  return Object.assign({}, ...Object.values(files));
}

const catalogues: Record<Locale, Record<string, string>> = {
  en: mergeCatalogue(CATALOGUE_FILES.en),
  fr: mergeCatalogue(CATALOGUE_FILES.fr),
};

function isLocale(value: unknown): value is Locale {
  return value === 'en' || value === 'fr';
}

function systemLocale(): Locale {
  return navigator.language.toLowerCase().startsWith('fr') ? 'fr' : 'en';
}

function storedLocale(): Locale | null {
  try {
    const value = window.localStorage.getItem(STORAGE_KEY);
    return isLocale(value) ? value : null;
  } catch {
    return null;
  }
}

function store(value: Locale | null): void {
  try {
    if (value) window.localStorage.setItem(STORAGE_KEY, value);
    else window.localStorage.removeItem(STORAGE_KEY);
  } catch {
    // No storage: the choice lasts as long as the page.
  }
}

let current: Locale = storedLocale() ?? systemLocale();
const listeners = new Set<() => void>();
document.documentElement.lang = current;

function show(locale: Locale): void {
  document.documentElement.lang = locale;
  if (locale === current) return;
  current = locale;
  listeners.forEach((listener) => listener());
}

export function getLocale(): Locale {
  return current;
}

/** The user picked a language. */
export function setLocale(locale: Locale): void {
  store(locale);
  show(locale);
}

/**
 * Applies the setting `ui.language` of the server (`null`: not set). It is the user's own: for them it wins,
 * and unset means the system's language again. Anyone else keeps what they picked in this browser.
 */
export function followServer(value: string | null, isUser: boolean): void {
  const server = isLocale(value) ? value : null;
  if (isUser) {
    store(server);
    show(server ?? systemLocale());
  } else {
    show(storedLocale() ?? server ?? systemLocale());
  }
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Re-renders the caller when the language changes. */
export function useLocale(): Locale {
  return useSyncExternalStore(subscribe, getLocale);
}

/** The text of `key`, its `{name}` places filled from `vars`; an unknown key is returned as it is. */
export function t(key: string, vars?: Record<string, string | number>): string {
  const catalogue = catalogues[current];
  if (!Object.hasOwn(catalogue, key)) return key;
  const text = catalogue[key];
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (place: string, name: string) =>
    Object.hasOwn(vars, name) ? String(vars[name]) : place,
  );
}

/** An actor as the board names it: the three reserved names are words, a role's instance is itself. */
export function actorName(label: string): string {
  switch (label) {
    case 'user':
      return t('auth.actorHuman');
    case 'lead':
      return t('auth.actorLead');
    case 'system':
      return t('auth.actorSystem');
    default:
      return label;
  }
}

/**
 * « by someone », whole, to follow a participle: a reserved name is not a person's name (« by User »), and the
 * one who reads is « you ».
 */
export function byActor(label: string, viewer?: Actor): string {
  if ((label === 'user' && viewer?.type === 'human') || (label === 'lead' && viewer?.type === 'lead')) {
    return t('actor.by.you');
  }
  if (label === 'user' || label === 'lead' || label === 'system') return t(`actor.by.${label}`);
  return t('actor.by.other', { who: label });
}

/** The locale dates are written in: the system's own variant when it speaks the chosen language. */
export function dateLocale(): string {
  return navigator.language.toLowerCase().startsWith(current) ? navigator.language : current;
}
