import { useEffect, useState, useSyncExternalStore, type FormEvent } from 'react';
import { useSetSetting, useSettings } from '../api/hooks';
import { dateLocale, t, useLocale } from '../i18n';
import {
  getThemeMode,
  getThemePlace,
  setThemeMode,
  setThemePlace,
  subscribeTheme,
  themeNow,
  type ThemeMode,
} from '../theme';
import { hoursOf } from '../theme/cycle';

const MODES: readonly ThemeMode[] = ['auto', 'light', 'dark'];

/** The title of the switch in `auto`: today's two hours, or why there are none. */
function autoTitle(): string {
  const hours = hoursOf(themeNow(), getThemePlace());
  if (hours.polar) return t(hours.polar === 'day' ? 'theme.titlePolarDay' : 'theme.titlePolarNight');
  const clock = new Intl.DateTimeFormat(dateLocale(), { hour: '2-digit', minute: '2-digit' });
  const at = (date: Date | null) => (date ? clock.format(date) : '–');
  return t('theme.autoTitle', { rise: at(hours.rise), set: at(hours.set) });
}

/**
 * The theme's switch: auto, light or dark, built as the language's. The user's choice is saved to `ui.theme` and
 * kept in the browser; anyone else's stays in the browser. The user also has a panel for the place.
 */
export function ThemeSwitch({ isUser }: { isUser: boolean }) {
  useLocale();
  const mode = useSyncExternalStore(subscribeTheme, getThemeMode);
  const place = useSyncExternalStore(subscribeTheme, getThemePlace);
  const settings = useSettings();
  const save = useSetSetting();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState('');
  const serverPlace = settings.data ? (settings.data.ui_location ?? null) : undefined;

  // The place is the setting's, for everyone: the sun's hours are the same for every viewer of the page.
  useEffect(() => {
    if (serverPlace !== undefined) setThemePlace(serverPlace);
  }, [serverPlace]);

  const choose = (next: ThemeMode) => {
    setThemeMode(next);
    if (isUser) save.mutate({ key: 'ui.theme', value: next });
  };

  const submit = (event: FormEvent) => {
    event.preventDefault();
    save.mutate({ key: 'ui.location', value: draft.trim() }, { onSuccess: () => setOpen(false) });
  };

  const toggle = () => {
    if (!open) {
      setDraft(serverPlace ?? '');
      save.reset();
    }
    setOpen(!open);
  };

  return (
    <div className="relative flex items-center gap-1">
      <div
        role="group"
        aria-label={t('theme.label')}
        title={mode === 'auto' ? autoTitle() : undefined}
        className="flex items-center gap-1"
      >
        {MODES.map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={option === mode}
            onClick={() => choose(option)}
            className="cursor-pointer px-2 py-0.5 font-medium"
            style={{
              backgroundColor: option === mode ? 'var(--wz-accent-soft)' : 'transparent',
              color: option === mode ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t(`theme.${option}`)}
          </button>
        ))}
      </div>
      {isUser && (
        <>
          <button
            type="button"
            aria-expanded={open}
            onClick={toggle}
            className="cursor-pointer px-2 py-0.5 font-medium"
            style={{
              color: place ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t('theme.place')}
          </button>
          {open && (
            <form
              onSubmit={submit}
              aria-label={t('theme.place')}
              className="absolute right-0 top-full z-20 mt-1 flex w-72 max-w-[85vw] flex-col gap-2 p-3"
              style={{
                backgroundColor: 'var(--wz-surface)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
                boxShadow: 'var(--wz-shadow-md)',
                color: 'var(--wz-text)',
              }}
            >
              <label className="flex flex-col gap-1">
                <span className="font-medium">{t('theme.placeLabel')}</span>
                <input
                  value={draft}
                  onChange={(event) => setDraft(event.target.value)}
                  placeholder={t('theme.placeExample')}
                  inputMode="decimal"
                  autoComplete="off"
                  className="px-2 py-1"
                  style={{
                    backgroundColor: 'var(--wz-bg)',
                    border: '1px solid var(--wz-border-strong)',
                    borderRadius: 'var(--wz-radius-sm)',
                    color: 'var(--wz-text)',
                  }}
                />
              </label>
              <p style={{ color: 'var(--wz-text-muted)' }}>{t('theme.placeHint')}</p>
              {save.isError && (
                <p role="alert" style={{ color: 'var(--wz-danger)' }}>
                  {save.error.message}
                </p>
              )}
              <button
                type="submit"
                disabled={save.isPending}
                className="cursor-pointer self-end px-3 py-1 font-medium"
                style={{
                  backgroundColor: 'var(--wz-accent)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('theme.placeSave')}
              </button>
            </form>
          )}
        </>
      )}
    </div>
  );
}
