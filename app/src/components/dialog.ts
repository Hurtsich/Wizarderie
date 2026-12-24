import { useEffect, useRef, useState, type RefCallback } from 'react';

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** The windows open now, the one on top last: the keyboard is its alone. */
const open: HTMLElement[] = [];

/** Nothing of the window has the focus: it fell on the page, on the window behind, on a button that went off. */
function lostTheFocus(dialog: HTMLElement): boolean {
  const active = document.activeElement;
  if (active === null || (active !== dialog && active.contains(dialog))) return true;
  return dialog.contains(active) && active.matches(':disabled');
}

/** Takes back a focus that fell out of the window on top. One put elsewhere on purpose stays there. */
function keepTheFocus(dialog: HTMLElement): void {
  if (open.at(-1) === dialog && lostTheFocus(dialog)) dialog.focus({ preventScroll: true });
}

function wrapTab(event: KeyboardEvent, dialog: HTMLElement): void {
  const items = Array.from(dialog.querySelectorAll<HTMLElement>(FOCUSABLE));
  const first = items[0] ?? dialog;
  const last = items.at(-1) ?? dialog;
  const active = document.activeElement;
  const outside = active === dialog || !dialog.contains(active);
  if (outside || active === (event.shiftKey ? first : last)) {
    event.preventDefault();
    (event.shiftKey ? last : first).focus();
  }
}

/**
 * What every window of the application owes the keyboard: the focus goes into it when it opens
 * (`[data-autofocus]` first, the window itself otherwise) and stays there — when the element that had
 * it goes, when a click lands beside a field —, Tab and Shift+Tab turn inside it, Escape closes the
 * one on top and no other, and the focus comes back to the element that had it before, when that
 * element is still on the page. Returns the ref of the window's element.
 *
 * The keys are read on the document, not on the window: a focus that fell on the page's body sends
 * them there, and Escape must close the window all the same.
 */
export function useModalDialog(shown: boolean, onClose: () => void): RefCallback<HTMLElement> {
  // Set by a callback ref: the window's element is known once it is in the document (and replaced
  // when a panel draws its loading state and then the card).
  const [dialog, setDialog] = useState<HTMLElement | null>(null);
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    if (!shown || dialog === null) return;
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    open.push(dialog);
    // A click beside a field then leaves the focus on the window, not on the page behind it.
    dialog.tabIndex = -1;
    (dialog.querySelector<HTMLElement>('[data-autofocus]') ?? dialog).focus();

    const onKeyDown = (event: KeyboardEvent) => {
      if (open.at(-1) !== dialog) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        // Nothing behind the window hears it: neither a menu left open nor another window.
        event.stopImmediatePropagation();
        close.current();
      } else if (event.key === 'Tab') {
        wrapTab(event, dialog);
      }
    };
    document.addEventListener('keydown', onKeyDown, true);

    // A click outside moves the focus once `focusout` is over: it is looked at just after.
    let later: ReturnType<typeof setTimeout> | undefined;
    const onFocusOut = () => {
      clearTimeout(later);
      later = setTimeout(() => keepTheFocus(dialog));
    };
    dialog.addEventListener('focusout', onFocusOut);
    // A button that is disabled, and in some browsers an element that is removed, loses it without an event.
    const changes = new MutationObserver(() => keepTheFocus(dialog));
    changes.observe(dialog, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ['disabled'],
    });

    return () => {
      open.splice(open.indexOf(dialog), 1);
      document.removeEventListener('keydown', onKeyDown, true);
      dialog.removeEventListener('focusout', onFocusOut);
      clearTimeout(later);
      changes.disconnect();
      if (before !== null && before !== document.body && before.isConnected) before.focus();
    };
  }, [shown, dialog]);

  return setDialog;
}
