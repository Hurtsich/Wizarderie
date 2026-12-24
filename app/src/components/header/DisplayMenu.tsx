import { useEffect, useId, useRef, useState } from 'react';
import { t, LOCALES, useLocale, type Locale } from '../../i18n';
import { ThemeSwitch } from '../ThemeSwitch';

/**
 * The header's one control: who is signed in, the language and the theme, behind a single button.
 * A user signs out from the settings; an actor with no settings page signs out here.
 */
export function DisplayMenu({
  actor,
  isUser,
  onLanguage,
  onSignOut,
}: {
  actor: string;
  isUser: boolean;
  onLanguage: (next: Locale) => void;
  /** Offered here only to an actor that has no settings page. */
  onSignOut: (() => void) | null;
}) {
  const locale = useLocale();
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const panel = useId();

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      setOpen(false);
      button.current?.focus();
    };
    document.addEventListener('pointerdown', outside);
    document.addEventListener('keydown', escape);
    return () => {
      document.removeEventListener('pointerdown', outside);
      document.removeEventListener('keydown', escape);
    };
  }, [open]);

  return (
    <div ref={root} className="relative ml-auto text-xs">
      <button
        ref={button}
        type="button"
        aria-expanded={open}
        aria-controls={panel}
        onClick={() => setOpen(!open)}
        className="min-h-11 cursor-pointer px-2.5 py-1 font-medium lg:min-h-0"
        style={{
          backgroundColor: open ? 'var(--wz-accent-soft)' : 'var(--wz-surface-muted)',
          color: open ? 'var(--wz-accent)' : 'var(--wz-text)',
          borderRadius: 'var(--wz-radius-sm)',
        }}
      >
        {t('menu.button')}
      </button>
      {open && (
        <div
          id={panel}
          className="absolute right-0 top-full z-30 mt-1 flex w-64 max-w-[85vw] flex-col gap-3 p-3"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border-strong)',
            borderRadius: 'var(--wz-radius)',
            boxShadow: 'var(--wz-shadow-md)',
            color: 'var(--wz-text)',
          }}
        >
          <p style={{ color: 'var(--wz-text-muted)' }}>{t('menu.signedInAs', { actor })}</p>
          <div role="group" aria-label={t('language.label')} className="flex items-center gap-1">
            {LOCALES.map((option) => (
              <button
                key={option}
                type="button"
                lang={option}
                aria-pressed={option === locale}
                onClick={() => onLanguage(option)}
                className="min-h-11 lg:min-h-0 cursor-pointer px-2 py-0.5 font-medium"
                style={{
                  backgroundColor: option === locale ? 'var(--wz-accent-soft)' : 'transparent',
                  color: option === locale ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t(`language.${option}`)}
              </button>
            ))}
          </div>
          <ThemeSwitch isUser={isUser} />
          {onSignOut && (
            <button
              type="button"
              onClick={onSignOut}
              className="min-h-11 lg:min-h-0 cursor-pointer self-start underline"
              style={{ color: 'var(--wz-text-muted)' }}
            >
              {t('auth.signOut')}
            </button>
          )}
        </div>
      )}
    </div>
  );
}
