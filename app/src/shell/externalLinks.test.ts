import { describe, expect, it, vi } from "vitest";
import { routeExternalLinks } from "./externalLinks";

function page(html: string): HTMLElement {
  document.body.innerHTML = html;
  return document.body;
}

describe("routeExternalLinks", () => {
  it("hands a blank-target http link to the shell and stops the webview", () => {
    const openExternal = vi.fn().mockResolvedValue(undefined);
    const stop = routeExternalLinks(document, { openExternal });
    page(
      '<a id="a" href="https://example.org/x" target="_blank"><b id="in">go</b></a>',
    );
    const ev = new MouseEvent("click", {
      bubbles: true,
      cancelable: true,
      button: 0,
    });
    document.getElementById("in")!.dispatchEvent(ev);
    expect(openExternal).toHaveBeenCalledWith("https://example.org/x");
    expect(ev.defaultPrevented).toBe(true);
    stop();
  });

  it("leaves other addresses, other targets and other buttons alone", () => {
    const openExternal = vi.fn().mockResolvedValue(undefined);
    const stop = routeExternalLinks(document, { openExternal });
    page(
      '<a id="m" href="mailto:a@b.c" target="_blank">m</a><a id="s" href="https://e.org">s</a><a id="r" href="https://e.org" target="_blank">r</a>',
    );
    for (const id of ["m", "s"]) {
      document
        .getElementById(id)!
        .dispatchEvent(
          new MouseEvent("click", { bubbles: true, cancelable: true }),
        );
    }
    document
      .getElementById("r")!
      .dispatchEvent(
        new MouseEvent("click", { bubbles: true, cancelable: true, button: 1 }),
      );
    expect(openExternal).not.toHaveBeenCalled();
    stop();
  });

  it("does nothing where the shell cannot open (a browser)", () => {
    const stop = routeExternalLinks(document, { openExternal: null });
    page('<a id="a" href="https://e.org" target="_blank">a</a>');
    const ev = new MouseEvent("click", { bubbles: true, cancelable: true });
    document.getElementById("a")!.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
    stop();
  });
});
