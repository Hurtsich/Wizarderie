# The page and the command line speak English and French; the server's refusals follow the request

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

## The command line's own sentences

`WZDR_LANG` chooses them too (the server's rule: the first tag starts with `fr`), in `crates/wzdr/src/text/`.

- **Both languages side by side where the sentence is said** (`tr!("card {id}", "carte {id}")`, `pick` for a
  fixed word): the compiler checks the places of both, a sentence cannot be added without its French beside it
  in view, and the English is the literal it was. Rejected: a table matched against the finished sentence, as
  for the refusals — the lines of a command hold people's own words.
- **`--help`** stays derived from the `///` comments; its French is a table keyed by the English sentence, put
  on the clap command before it parses. A test fails on a sentence with no French and on a French nobody says.
- **Usage errors:** clap has no catalogue, so the common kinds are written again from the error's context; an
  uncommon one is left in clap's English. Streams and exit codes are clap's.
- **The lead of the desktop application** is an agent: its terminal does not inherit `WZDR_LANG`. A run's
  environment is built by the server and never held it.
- **The words** are the page's (`fr.json`) and the refusals': run, harnais, bac à sable, worktree, gel.
- **The renderers of the core the command line prints** (`home::lines_in`, `EndCause::french_sentence`,
  `answer_words_in`, `Why::french_sentence`) take the language as an argument: the core still reads no environment.

## What stays in English

What a harness reads (the hooks, the digest), the documents, keys and codes of `--json` (an error's `message`
follows the language, as the server's refusals do), the field names a command prints (`status:`, `main_branch:`),
the parser's detail inside a usage error (« invalid digit found in string »), stored words (statuses, priorities, run kinds, column
names), what one types back, and what the server composed: the lead's digest, the details of
a harness, of the sandbox, of `setup` and of the diagnostic, the refusals no pattern knows, the engine's lines
about oversized skills. The errors of the desktop shell too. What people and agents write (titles, comments,
notes, requests) is never translated, nor are identifiers (role names, harness ids). Adding a refusal to
`rules.rs` means adding its pattern to `refusals.rs`.

## Next

- **Done: the reason a card waits**, by each reader: `GET /api/cards/{id}/why` returns the code and its
  values (`why`) beside the sentence, so the page writes it from the catalogue (`whyText.ts`), the server's
  English sentence staying as the fallback for a code the page does not know. `wzdr card show` and `wzdr why` do the same
  with `Why::french_sentence`; the server's answer is unchanged, `--json` included. What the reason quotes (a
  freeze's reason, the detail of a harness, of the sandbox or of a project) stays as it was written.
- **Done: the command line**, above. Agents keep reading English.
