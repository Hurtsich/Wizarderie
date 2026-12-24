import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * What every window of the application owes the keyboard: the focus goes into it when it opens
 * (`[data-autofocus]` first, the window itself otherwise), Tab and Shift+Tab stay inside it, Escape
 * closes the innermost one (the event stops there, so an outer window stays open) and the focus
 * comes back to the element that had it before, when that element is still on the page.
 */
export function useModalDialog(open: boolean, onClose: () => void) {
  // Set by a callback ref: the window's element is known once it is in the document (and replaced
  // when a panel draws its loading state and then the card).
  const [dialog, setDialog] = useState<HTMLElement | null>(null);
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    if (!open || dialog === null) return;
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const first = dialog.querySelector<HTMLElement>('[data-autofocus]') ?? dialog;
    if (first === dialog && !dialog.hasAttribute('tabindex')) {
      dialog.setAttribute('tabindex', '-1');
    }
    first.focus();
    return () => {
      if (before !== null && before !== document.body && before.isConnected) {
        before.focus();
      }
    };
  }, [open, dialog]);

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close.current();
      return;
    }
    if (event.key !== 'Tab' || dialog === null) return;
    const items = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
    if (items.length === 0) {
      event.preventDefault();
      dialog.focus();
      return;
    }
    const first = items[0];
    const last = items[items.length - 1];
    const active = document.activeElement;
    const outside = active === null || !dialog.contains(active);
    if (event.shiftKey && (outside || active === first || active === dialog)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (outside || active === last || active === dialog)) {
      event.preventDefault();
      first.focus();
    }
  };

  return { dialogRef: setDialog, onKeyDown };
}
