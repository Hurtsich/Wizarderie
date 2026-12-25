# Screens

The application is one page served on `127.0.0.1`, in your browser (`wzdr open`) or in the desktop application. The bar at the top leads to every screen.

```figure
screens-schema
```

## Around every screen

- **The bar**: Home (with the number of things waiting for you), Board, Projects, Mine, Deliverables, Lead, Settings (a dot when an incident is open) and Docs.
- **Display**: language (English or French), theme (auto, light, dark; auto follows the sun at the place you give), who is signed in, and **Sign out** (browser only; it signs out every tab).
- **The status bar**: the dispatcher (active or paused, runs out of the cap), the harnesses (a suspended one can be resumed), the sandbox and the lead.
- **Sign in**: `wzdr open` signs you in; otherwise the screen asks for the code it prints, or your token.
- **No connection** (desktop application): it says whether the server was stopped or cannot start, and offers to try again.

![The sign-in screen](../../html/images/en/sign-in.webp)

## Home

What waits for you, block by block: requests, cards to validate, to review, gestures, to relaunch, mentions, then the cards the lead may validate. It has the answers given, your notes, the sessions in progress and the logbook. While the installation is incomplete it shows its six steps and the commands for them; on an empty board it offers to create a first card or project.

![The Home page: what waits for you](../../html/images/en/home.webp)

## Board

The five columns, one lane per project (fold or unfold a lane). Drag a card to move it; **New card** creates one. A tile shows the priority, who holds the card, whether it is frozen, approved, running or merged.

![The board and its five columns](../../html/images/en/board.webp)

A click opens the **card panel**: description, why it moves or not, the changes of its branch, review buttons, validation, freeze, sub-cards, comments, runs with their logs, requests and gestures, and delivered files.

![The card panel: reason, changes, validation, runs](../../html/images/en/card.webp)

```figure
screens-graph
```

## A request

The page of one request: its context, its options with what each implies and which is recommended, the steps or criteria, your choice, fields and words.

![A decision request and its answer form](../../html/images/en/request.webp)

## Mine

The cards you hold: assigned to you (gestures included) or for you to review.

![My cards](../../html/images/en/mine.webp)

## Projects and a project

**Projects** lists a tile per project, archived ones apart, and creates one from the path of a repository. A project's page edits its name, status, description, main branch, check command and way of merging, its links and other repositories, and holds the specification with its history, differences and restore.

![The Projects page](../../html/images/en/projects.webp)

![A project’s page](../../html/images/en/project.webp)

## Deliverables

The files the cards handed over, by project: open in a new tab, download, copy the path; replaced versions can be shown.

![The Deliverables page](../../html/images/en/deliverables.webp)

## Lead

The lead's terminal, inside the desktop application only. In a browser it says how to build the application or run `wzdr lead start`.

![The Lead page in a browser](../../html/images/en/lead.webp)

## Settings

Nine pages for you and the lead: General, Harnesses, Roles, Configuration, Incidents, Diagnostic, Consumption, Performance, Time line. [Each is described here](settings-and-operations.md).

![The General settings](../../html/images/en/settings.webp)

## Docs

This guide in your language, and the reference pages in English, with a search. The same pages are in `docs/html/`, readable from the disk without a network.

![The Docs tab](../../html/images/en/docs.webp)

An address that leads nowhere shows a **Page not found** screen with a link back.

## Read next

- [Commands](commands.md) — the same acts from a terminal.
