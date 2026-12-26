# Going back with a draft is asked once the address has moved, then undone

Date: 2026-12-26.

## Context

The editor of a specification asked before a link was followed or the tab closed, and nothing when the browser
went back or forward: the draft was lost without a word. The router's way of blocking a navigation, `useBlocker`,
needs a data router, a different shape for the whole page.

## Decision

- The router stays as it is. One `popstate` listener is added as the page's code is read, so ahead of the
  router's: Chromium calls the listeners of `window` in the order they were added, the capture phase changing
  nothing. The editor hands it its question only while its draft differs.
- A refusal hides the event from the router and walks the history back by the difference of the two positions.
  The position is `idx`, which the router writes in each entry's state: what else writes an entry keeps that state.
- An entry without `idx` cannot be measured: the draft's address is pushed again, and what was ahead is lost.

## Consequences

`idx` is the router's own field, not part of its public interface: an upgrade of `react-router` is checked by the
tests of the editor. The address shows the destination while the question is open.
