# Day and night: a tinted hour and one flip, never a mix of text (I2, C25)

Date: 2026-12-12. Plan: `docs/plans/I2.md` §12, K5, open point P2 (answered by the user on 2026-12-12: the tinted
hour with a flip). Measures: `docs/plans/i2/measures.md` N1.

## What changed

The theme follows the sun. In `auto` the page is light by day and dark by night; round each crossing of the horizon
(−0.833°) it spends one hour — thirty minutes before, thirty after — in which its backgrounds drift toward a dusk
tint, the scheme flips once at the crossing in a 2 s cross-fade, and the backgrounds come back. `light` and `dark`
force a scheme. The sun's hours come from the setting `ui.location` (computed, never fetched); without it they are
07:00 and 19:00 local time.

## The table of §12.1 — why not a straight mix

The specification asks that colours interpolate from the light theme to the dark one over an hour. On this palette,
mixed in OKLab (WCAG 2 contrast of the pair, measured N1):

| Pair | Light | 25 % | 50 % | 75 % | Dark |
|---|---|---|---|---|---|
| `text` on `surface` | 17.77 | 5.25 | 1.19 | 3.85 | 14.05 |
| `text` on `bg` | 16.57 | 4.77 | 1.04 | 4.47 | 15.31 |
| `text-muted` on `surface` | 6.28 | 2.70 | 1.04 | 2.71 | 6.75 |

Text is darker than its background in one theme and lighter in the other, so every pair crosses 1:1: the text
pairs hold 4.5:1 only below 6.5 % and above 91.5 % of the mix, and the page could not be read for about fifty
minutes of the hour. No easing avoids it.

## What was chosen instead, and why

- **Text is never mixed.** Only the ten backgrounds of `MOVING` move, by `turn` × 10 % toward a tint per scheme
  (`#b37736` light, `#aa705b` dark). At 10 % the worst text pair holds 4.62:1 and the worst state pair 3.23:1,
  measured on the forty steps by `cycle.test.ts`; at 12 % the worst is 4.50, inside the rounding of an 8-bit
  colour, and at 13 % it fails — so 10 % keeps a margin a test is not a knife's edge on.
- **One flip, not a fade of the whole palette.** The scheme changes at the crossing, in a cross-fade of the page
  (View Transitions; at once where the browser has none or reduced motion is asked). A choice of the user and the
  first paint are never faded.
- **Rejected: the straight mix** as the specification words it — unreadable for fifty minutes (above).
  **Rejected: no hour at all, a flip at sunset** — readable, but it drops the specification's feeling of a day that
  turns; the tinted hour costs one function and one test.
- **The bar of a state's word on its soft fill is 3:1 here, 4.5:1 from the design pass (C26).** Today's palette
  holds 3.57 at rest and 3.23 at the full tint; bringing it to 4.5 is choosing colours, which the pass owns. No
  colour value of `tokens.css` is changed by this card.

## Choices made while building

- **The place has a browser copy** (`wzdr.location`, as the mode has `wzdr.theme`), so the first paint already
  knows it: without it a page opened at dusk would be painted for 07:00–19:00 until the settings arrive.
- **The place is read from the setting for every viewer** (the sun's hours are the same for all), written by the
  user's panel only.
- **A day with no crossing** (polar day or night) has no hour: the scheme is the sun's side, `turn` 0.
- **The clock is injected** — `localStorage`'s `wzdr.clock` — and `startTheme` takes a fake root and clock for a
  unit test; the browser suites pin `wzdr.theme` to `light` (`app/e2e/support.ts`, untouched).
