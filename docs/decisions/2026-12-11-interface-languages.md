# The page speaks English and French; the server and the command line speak English in I1

## Context

The user asked for both languages from the first version, with English only in the code.

## Decision

- **Two catalogues** in the front, `en.json` and `fr.json`, with the same keys and the same `{name}` places:
  a test compares them. No translation library: `t()` stays the one entry.
- **Which language:** the system's (`navigator.language`: French if it starts with `fr`, else English), until
  somebody picks one with the switch in the header.
- **Where the choice is kept:** for the user, the setting `ui.language` (`en`, `fr`, or empty for the
  system's), so every window and machine follows it. The browser keeps a copy because the screen that asks
  for the token has no server to read. Only the user may change a setting, so anyone else's choice stays in
  their browser. `wzdr setting set ui.language ""` goes back to the system's language.
- **Stored words are translated by the page:** statuses, priorities, run kinds, end causes and the actors
  `user`, `lead` and `system`.

## What stays in English in I1

Sentences written by the server: the message of a refused request, the
detail of a harness or of the sandbox, the errors of the desktop shell, and everything the command line
prints. What people and agents write (titles, comments, notes, requests) is never translated, nor are
identifiers (role names, harness ids).

## Next

- **Done: the reason a card waits**, in the front alone: `GET /api/cards/{id}/why` returns the code and its
  values (`why`) beside the sentence, so the page writes it from the catalogue (`whyText.ts`), the server's
  English sentence staying as the fallback for a code the page does not know.
- **Errors** return a code and an English message: the values in the message must travel as fields before the
  page can translate it.
- **The command line** would then take a catalogue in `wzdr_core::text`, chosen by `ui.language`. Agents keep
  reading English.
