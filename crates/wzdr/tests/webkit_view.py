#!/usr/bin/env python3
"""The board in a real WebKitGTK view, with no screen: `webkit_view.py <url> <seconds>`.

Starts a `broadwayd` of its own in `$XDG_RUNTIME_DIR` (the caller gives a private one: no display
number and no port to share), opens `<url>` in a WebKit view on it, and prints one line per card
whose title `wk-<n>-<ms since epoch>` comes on the page: `seen <n> <ms between the title's time and
its coming>`. `theme <mode> <background>` is printed when the root's `data-theme` or the body's
computed background colour changes. `stream` is printed once the page's request to `/api/stream` has
its response: from there on its stream is open. It ends after `<seconds>`, or as soon as its
standard input closes. Exit code 3 and a line `missing …`: WebKitGTK 4.1 for Python or `broadwayd` is
not installed. Exit code 4 and a line `failed …`: the display did not start (a socket's name is 107
bytes at most: `$XDG_RUNTIME_DIR` has to be short).
"""
import ctypes
import os
import signal
import shutil
import subprocess
import sys
import time

OBSERVER = """
(() => {
  const seen = new Set();
  let lastTheme = '';
  const post = (line) => window.webkit.messageHandlers.wzdr.postMessage(line);
  const checkTheme = () => {
    if (!document.body) return;
    const theme = document.documentElement.dataset.theme || 'unset';
    const bg = getComputedStyle(document.body).backgroundColor;
    const key = theme + '|' + bg;
    if (key === lastTheme) return;
    lastTheme = key;
    post('theme ' + theme + ' ' + bg);
  };
  const scan = () => {
    const text = document.body ? document.body.textContent : '';
    for (const match of text.matchAll(/wk-(\\d+)-(\\d{13})/g)) {
      if (seen.has(match[1])) continue;
      seen.add(match[1]);
      post('seen ' + match[1] + ' ' + (Date.now() - Number(match[2])));
    }
    checkTheme();
  };
  new MutationObserver(scan).observe(document, {
    childList: true,
    subtree: true,
    characterData: true,
    attributes: true,
    attributeFilter: ['data-theme'],
  });
  document.addEventListener('DOMContentLoaded', checkTheme);
  // The page's own fetch, untouched: only the moment its stream opens is told.
  const fetch = window.fetch;
  window.fetch = async (...args) => {
    const response = await fetch(...args);
    if (String(args[0] instanceof Request ? args[0].url : args[0]).includes('/api/stream')) post('stream');
    return response;
  };
})();
"""


def missing(what: str) -> None:
    print(f"missing {what}", flush=True)
    sys.exit(3)


def main() -> None:
    url, seconds = sys.argv[1], float(sys.argv[2])
    if shutil.which("broadwayd") is None:
        missing("broadwayd")
    try:
        import gi

        gi.require_version("Gtk", "3.0")
        gi.require_version("WebKit2", "4.1")
    except (ImportError, ValueError) as error:
        missing(f"WebKitGTK 4.1 for Python ({error})")

    # The display's own socket is an abstract one, named after `$XDG_RUNTIME_DIR`: the file to wait
    # for is the one of its HTTP side, bound last.
    http = os.path.join(os.environ["XDG_RUNTIME_DIR"], "http.socket")
    display = subprocess.Popen(
        ["broadwayd", "--unixsocket", http, ":0"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        # PR_SET_PDEATHSIG: the display goes with this process, however it ends.
        preexec_fn=lambda: ctypes.CDLL(None).prctl(1, signal.SIGTERM),
    )
    try:
        deadline = time.time() + 10
        while not os.path.exists(http):
            if time.time() > deadline:
                print(f"failed to start broadwayd on {http}", flush=True)
                sys.exit(4)
            time.sleep(0.02)
        os.environ["GDK_BACKEND"] = "broadway"
        os.environ["BROADWAY_DISPLAY"] = ":0"
        from gi.repository import GLib, Gtk, WebKit2

        manager = WebKit2.UserContentManager()
        manager.register_script_message_handler("wzdr")
        manager.connect(
            "script-message-received::wzdr",
            lambda _manager, result: print(result.get_js_value().to_string(), flush=True),
        )
        manager.add_script(
            WebKit2.UserScript.new(
                OBSERVER,
                WebKit2.UserContentInjectedFrames.TOP_FRAME,
                WebKit2.UserScriptInjectionTime.START,
                None,
                None,
            )
        )
        view = WebKit2.WebView.new_with_user_content_manager(manager)
        window = Gtk.Window()
        window.set_default_size(1280, 800)
        window.add(view)
        window.show_all()
        version = (WebKit2.get_major_version(), WebKit2.get_minor_version(), WebKit2.get_micro_version())
        print("webkit %d.%d.%d" % version, flush=True)
        view.load_uri(url)
        GLib.timeout_add(int(seconds * 1000), Gtk.main_quit)
        GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_HUP, lambda *_: Gtk.main_quit())
        Gtk.main()
    finally:
        display.terminate()
        display.wait()


if __name__ == "__main__":
    main()
