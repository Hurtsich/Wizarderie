import type { Shell } from "./index";

/**
 * In the desktop shell a `target="_blank"` link does nothing by itself: the webview has no window to open.
 * Where the shell can open an address (`openExternal`), a click on such an `http(s)` link is taken and
 * handed to it; in a browser the shell has none and the link is left to the browser. Returns the cleanup.
 */
export function routeExternalLinks(
  doc: Document,
  shell: Pick<Shell, "openExternal">,
): () => void {
  const open = shell.openExternal;
  if (!open) return () => {};
  const onClick = (event: MouseEvent) => {
    if (event.defaultPrevented || event.button !== 0) return;
    const target = event.target instanceof Element ? event.target : null;
    const link = target?.closest('a[target="_blank"]');
    const href = link?.getAttribute("href");
    if (!href || !/^https?:\/\//i.test(href)) return;
    event.preventDefault();
    void open(href).catch(() => {});
  };
  doc.addEventListener("click", onClick);
  return () => doc.removeEventListener("click", onClick);
}
