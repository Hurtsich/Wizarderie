import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { useLocation } from 'react-router';
import { t } from '../../i18n';

/**
 * The application's one navigation: a row on a wide window, folded behind a button on a narrow one, so
 * that the header stays one row. `marks` is what the button says while the links are folded away.
 */
export function NavMenu({
  marks,
  said,
  children,
}: {
  marks: ReactNode;
  /** The words of the marks, for who does not see them. */
  said: string[];
  children: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const panel = useId();
  const { pathname, search } = useLocation();

  useEffect(() => setOpen(false), [pathname, search]);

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
    <div ref={root} className="flex items-center gap-x-4">
      <button
        ref={button}
        type="button"
        data-nav-menu
        aria-label={said.length > 0 ? [t('nav.menu'), ...said].join(', ') : undefined}
        aria-expanded={open}
        aria-controls={panel}
        onClick={() => setOpen(!open)}
        className="inline-flex min-h-11 cursor-pointer items-center gap-1.5 px-3 text-sm font-medium lg:hidden"
        style={{
          backgroundColor: open ? 'var(--wz-accent-soft)' : 'var(--wz-surface-muted)',
          color: open ? 'var(--wz-accent)' : 'var(--wz-text)',
          borderRadius: 'var(--wz-radius)',
        }}
      >
        {t('nav.menu')}
        {marks}
      </button>
      <nav
        id={panel}
        aria-label={t('app.name')}
        // A link to the page already open changes no address: the click itself folds the panel.
        onClick={(event) => {
          if ((event.target as Element).closest('a')) setOpen(false);
        }}
        className={`${open ? 'flex' : 'hidden'} absolute inset-x-0 top-full z-30 flex-col gap-1 border-b border-[var(--wz-border-strong)] bg-[var(--wz-surface)] p-2 text-sm shadow-[var(--wz-shadow-md)] lg:static lg:flex lg:flex-row lg:items-center lg:border-0 lg:p-0 lg:shadow-none`}
      >
        {children}
      </nav>
    </div>
  );
}
