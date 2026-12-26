/**
 * A say on the browser's back and forward before the router hears of them. `window` calls its `popstate`
 * listeners in the order they were added, and Chromium does so whatever their phase: this one is added as the
 * module is read, ahead of the router's, which is added when the page is drawn. A guard that stops the event
 * keeps the router where it is.
 */
type Guard = (event: PopStateEvent) => void;

let guard: Guard | null = null;

window.addEventListener('popstate', (event) => guard?.(event));

/** Gives `next` that say until the returned function is called. */
export function guardHistory(next: Guard): () => void {
  guard = next;
  return () => {
    if (guard === next) guard = null;
  };
}
