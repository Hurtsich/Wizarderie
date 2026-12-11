# The page speaks English and French; the server's refusals follow the request, the rest stays English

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

## The refusals of the API follow the request's language

The rules refuse in English, once, where they decide (217 sites; no key to thread through every one).
`wzdr_core::refusals` holds the French beside the English as sentence patterns with `{name}` values: a layer
of the server (`speak_the_language_asked`) reads `Accept-Language` on a request, and on an error reply matches
the message against the patterns and writes the French one. The page sends its language (`client.ts`), the
command line `WZDR_LANG` (default `en`), so **agents, which set neither, keep reading English**. A sentence no
pattern matches stays English — a worse sentence, never a lost one. A test round-trips every pattern, and one
over HTTP plays a real refusal in both languages. Rejected: a key and its values in the error object — it
would have meant a key at every one of the 217 sites, and a catalogue in the page *and* one in the command line.

## What stays in English

The refusals no pattern knows (the engine's, the harness's, the store's less common ones), the detail of a
harness or of the sandbox, the errors of the desktop shell, the command line's own sentences and everything it
prints besides the server's refusals. What people and agents write (titles, comments, notes, requests) is never
translated, nor are identifiers (role names, harness ids). Adding a refusal to `rules.rs` means adding its
pattern to `refusals.rs`.

## Next

- **Done: the reason a card waits**, in the front alone: `GET /api/cards/{id}/why` returns the code and its
  values (`why`) beside the sentence, so the page writes it from the catalogue (`whyText.ts`), the server's
  English sentence staying as the fallback for a code the page does not know.
- **The rest of the command line** (its tables and sentences) would take a catalogue chosen by `WZDR_LANG`.
  Agents keep reading English.
