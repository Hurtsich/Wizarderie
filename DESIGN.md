---
name: wzdr
description: A sober, dense, calm operator's board for one human and many agents; neutral surfaces, one blue accent, colour kept for states.
colors:
  bg: "#f6f7f9"
  surface: "#ffffff"
  surface-muted: "#eef0f4"
  surface-hover: "#e5e8ef"
  text: "#17181a"
  text-muted: "#5a6070"
  text-inverse: "#ffffff"
  border: "#d8dce4"
  border-strong: "#b4bac8"
  accent: "#1d4ed8"
  accent-hover: "#1e40af"
  accent-soft: "#dbeafe"
  info: "#0c6680"
  info-soft: "#e0f2fe"
  success: "#166534"
  success-soft: "#dcfce7"
  warning: "#92400e"
  warning-soft: "#fef3c7"
  danger: "#b91c1c"
  danger-soft: "#fee2e2"
  neutral: "#4b5563"
  neutral-soft: "#e5e7eb"
  terminal-bg: "#111317"
  terminal-text: "#e8e9eb"
  terminal-cursor: "#60a5fa"
typography:
  headline:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 600
    lineHeight: 1.3
  title:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 600
    lineHeight: 1.3
  body:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.55
  label:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 500
    lineHeight: 1.4
  mono:
    fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
    lineHeight: 1.4
  markdown-h2:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "1rem"
    fontWeight: 600
  markdown-h3:
    fontFamily: "ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 600
  markdown-code:
    fontFamily: "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"
    fontSize: "0.8125rem"
    fontWeight: 400
rounded:
  sm: "0.25rem"
  md: "0.375rem"
  lg: "0.625rem"
spacing:
  xs: "0.25rem"
  sm: "0.5rem"
  md: "0.75rem"
  lg: "1.25rem"
components:
  tile:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.md}"
    padding: "0.625rem"
  badge-state:
    backgroundColor: "{colors.neutral-soft}"
    textColor: "{colors.neutral}"
    rounded: "{rounded.sm}"
    padding: "0.125rem 0.375rem"
  badge-proposal:
    backgroundColor: "{colors.accent-soft}"
    textColor: "{colors.accent}"
    rounded: "{rounded.sm}"
    padding: "0.125rem 0.375rem"
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.text-inverse}"
    rounded: "{rounded.md}"
  awaiting-block:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.lg}"
---

# Design System: wzdr

This file is the authority for the look. A screen that disagrees with it is wrong, not the file. It was recorded
from the pages as they were built (the design pass, card C26), beside `PRODUCT.md` (who reads the board and for
which jobs). The source of every value is `app/src/styles/tokens.css`; this page says what each is for.

## Overview

**Creative North Star: "the operator's desk".** A tool read for hours by one technical person who comes back after
time away: it has to be scanned quickly, and then be quiet. Neutral surfaces do everything; one blue accent marks
what is the user's to act on; colour is kept for states and never decorates. There is no mascot, no ornament, no
image, no font file and nothing fetched.

**Key characteristics:**

- Neutrals carry the page; the accent is rare, so it is seen.
- A state is a colour, a word **and** a shape — never one of them alone.
- What waits for the user is the strongest element of the home page; the board is the densest and plainest page.
- Nothing moves by itself. The one motion is the day's flip, and it obeys reduced motion.
- Every text holds 4.5:1 against its ground at every minute of the day, in both themes. A test holds it.

## Colors

A cool neutral ladder, one accent, six state families. Each state family has a text colour and a soft fill for
its badge; the pair is tested.

### Tokens and what each is for

| Token | Light | Dark |
|---|---|---|
| `--wz-bg` | `#f6f7f9` | `#111317` |
| `--wz-surface` | `#ffffff` | `#191c22` |
| `--wz-surface-muted` | `#eef0f4` | `#22262f` |
| `--wz-surface-hover` | `#e5e8ef` | `#2b303b` |
| `--wz-text` | `#17181a` | `#e8e9eb` |
| `--wz-text-muted` | `#5a6070` | `#9ca3b4` |
| `--wz-text-inverse` | `#ffffff` | `#111317` |
| `--wz-border` | `#d8dce4` | `#2c313c` |
| `--wz-border-strong` | `#b4bac8` | `#414858` |
| `--wz-accent` | `#1d4ed8` | `#7cb4fb` |
| `--wz-accent-hover` | `#1e40af` | `#93c5fd` |
| `--wz-accent-soft` | `#dbeafe` | `#1e3a5f` |
| `--wz-info` | `#0c6680` | `#38bdf8` |
| `--wz-info-soft` | `#e0f2fe` | `#14364a` |
| `--wz-success` | `#166534` | `#4ade80` |
| `--wz-success-soft` | `#dcfce7` | `#143823` |
| `--wz-warning` | `#92400e` | `#fbbf24` |
| `--wz-warning-soft` | `#fef3c7` | `#3d2c0d` |
| `--wz-danger` | `#b91c1c` | `#f87171` |
| `--wz-danger-soft` | `#fee2e2` | `#431818` |
| `--wz-neutral` | `#4b5563` | `#9ca3af` |
| `--wz-neutral-soft` | `#e5e7eb` | `#272b35` |
| `--wz-terminal-bg` | `#111317` | `#111317` |
| `--wz-terminal-text` | `#e8e9eb` | `#e8e9eb` |
| `--wz-terminal-cursor` | `#60a5fa` | `#60a5fa` |

(`--wz-overlay` is the veil under a dialog, `rgba` in both themes.) What each is for:

- **Grounds**: `bg` is the page, `surface` a tile, a block or a dialog, `surface-muted` a column or a quiet badge,
  `surface-hover` a hovered row. These four, and the six `-soft` fills, are the only colours that drift toward the
  dusk tint during the hour of the transition.
- **Text**: `text` for words, `text-muted` for what is secondary (an id, a date, a label), `text-inverse` for the
  word on an accent fill. Text never drifts.
- **Borders**: `border` frames, `border-strong` frames what waits for the user and the quiet outlines of a form.
- **Accent** (`accent`, `accent-hover`, `accent-soft`): the user's own action and the current place — the primary
  button, the current tab, a link, a gesture asked of the user. It is **never a state's colour**.
- **States**: `info` (running, active), `success` (approved, merged, succeeded, available), `warning` (frozen,
  waiting on a review, suspended), `danger` (returned, failed, unavailable, a refusal), `neutral` (archived,
  stopped). Each on its `-soft` fill.
- **Terminal**: `terminal-bg`, `terminal-text`, `terminal-cursor` — the lead's terminal is dark in both themes, as
  a terminal is, with the same values in both blocks and never tinted. `terminal-text` on `terminal-bg` is 15.3:1.

### Named rules

**The Variable Rule.** A component holds no colour and no per-theme variant: it reads a variable. Only
`tokens.css` and `app/src/theme/` write a colour; `app/src/styles/literals.test.ts` fails on a literal anywhere else.

**The Meaning Rule.** Colour says a state or marks the one accent. A tile's priority is plain text on a neutral
fill (`medium`, `low`) and takes a colour only when it asks for attention (`high`, `urgent`).

**The Bar Rule.** Every text pair holds 4.5:1 — the eleven text pairs, the six states on their soft fills, and the
terminal's — at rest and at each of the forty steps of the day's transition, in both themes (`cycle.test.ts`, part
of `make check`). A token drawn as text on a ground the list does not pair it with joins the list first. The
lowest text pair measured is 4.66:1, the lowest state pair 4.80:1.

## Typography

**Font:** the system's own (`ui-sans-serif, system-ui, …`) and `ui-monospace` for ids, times and code. No file is
shipped or fetched.

**Character:** plain and legible at small sizes; hierarchy by weight and size, never by a second face.

### Hierarchy

- **Headline** (600, 1.25–1.5 rem): the page's count or its title — « 3 things wait for you ».
- **Title** (600, 1–1.125 rem): a page's heading, a column's, a block's.
- **Body** (400, 0.875 rem, 1.55): what is read — a tile's title, a Markdown description. Long text stays in the
  Markdown block, which wraps anywhere and never makes the page scroll sideways.
- **Label** (500–600, 0.75 rem; uppercase for a block's heading): badges, ids, dates, the status bar.
- **Mono** (0.75 rem): ids, versions, times, and the terminal (13 px).

The type scale in use is Tailwind's `text-xs`, `text-sm`, `text-base`, `text-lg`, `text-xl`, `text-2xl`: six steps.
The one exception is rendered Markdown (`.wz-markdown`): headings 1.125 (the Title step) / 1 / 0.9375 rem and inline code 0.8125 rem — the last
three named `markdown-h2`, `markdown-h3` and `markdown-code` in the front matter —
sized to sit inside body text.

## Layout

Two widths are designed and tested: **1280 px** (a desk) and **390 px** (a narrow window or a phone). The page never
scrolls sideways at either (`assertNoHorizontalOverflow`). The home page is a single column, `max-w-5xl`, centred;
the board and the lists use the whole width — five columns at 1280 px, stacked at 390 px.

Below 1024 px the header is one row of 64 px at most: the name, a « Menu » button that unfolds the navigation
(it keeps the number of what waits and the incident dot), and the display menu. The guide's lists of pages and
headings fold behind a button, the settings tabs are one row that scrolls, and an empty column takes no more than
its title and its line.

Spacing is four steps: `--wz-space-xs` 4 px, `--wz-space` 8 px, `--wz-space-md` 12 px, `--wz-space-lg` 20 px;
inside a component the Tailwind steps of the same rhythm (`gap-1.5`, `p-2.5`, `px-3`, `py-2`). Radii: 4 px for a
badge, 6 px for a tile or a field, 10 px for a block.

**A dense page may not have:** a shadow heavier than the tile's hairline, a colour that is not a state or the accent, a decorative
element, a modal over its own content for something a line could say, or a hidden control — the board is the
densest page and the plainest.

## Elevation & Depth

Flat at rest. A tile has `--wz-shadow-sm` (a hairline lift). **`--wz-shadow-md` belongs to what waits for the
user** on the home page and to dialogs: it is the one depth the page uses to say « this first ».

### Named rules

**The First Block Rule.** The home page's first block is its strongest element: larger words (`text-base` against
`text-sm`), a strong border and the deeper shadow; the blocks under it (answers, notes, sessions, the logbook) stay
flat. The lead's block is the same weight — it is never dimmed by opacity, which would break the bar.

## Components

### How a state is shown

| State | Colour | Word (EN) | Shape |
|---|---|---|---|
| running, active | `info` | « Running … », « Active » | filled circle |
| frozen, paused, suspended | `warning` | « Frozen », « Paused » | two bars |
| review: waiting / changes asked | `warning` | the review's word | diamond |
| approved | `success` | « Approved » | check |
| merged, succeeded, ready, ok | `success` | « Merged », « Succeeded » | check |
| failed, returned, unavailable | `danger` | the cause's word | cross |
| stopped, asked, archived | `neutral` / `warning` | « Stopped » … | square |

The shape is drawn by `StateMark` (a square of `currentColor` clipped to the shape — no image, no text, hidden from
a screen reader, which hears the word). No state takes the accent's colour.

### Tiles, badges, buttons

- **Tile**: `surface`, 1 px `border`, 6 px radius, a hairline shadow; its badges are 12 px, 4 px radius.
- **Primary button**: `accent` fill, `text-inverse` word, the one filled button of a view.
- **Quiet control** (a tab, a switch segment): no fill at rest; the current one takes `accent-soft` and `accent`.
- **Terminal**: its three tokens; the frame is the page's `border` and 10 px radius.

## The sun's cycle

`theme/cycle.ts`. In `auto` the page follows the sun's hours (the setting `ui.location`, else 07:00 and 19:00).
During the hour round each crossing (30 minutes either side) the **grounds** drift toward a dusk tint by at most
10 % (`#b37736` in the light theme, `#aa705b` in the dark one); text, borders, the accent and the states never move.
At the crossing the page flips once, in a cross-fade of 2 s (at once under reduced motion). A choice of the user and
the first paint are never faded. Forty steps are measured against the bar above.

## Do's and Don'ts

- **Do** read a variable of `tokens.css`; **don't** write a colour anywhere else (`literals.test.ts`).
- **Do** give a state its word and its shape beside its colour; **don't** tell two states apart by colour alone.
- **Do** keep the accent for the user's own action; **don't** use it for a state.
- **Do** keep every new text token or ground in the pairs `cycle.test.ts` measures; **don't** loosen a bar.
- **Do** add a token to both blocks of `tokens.css`; **don't** rename or remove one.
- **Don't** add an image, a font file, a mascot, an ornament, a stripe on the side of a card, or any motion that
  starts by itself.
- **Don't** make a page the user reads for hours louder than what waits for the user.
