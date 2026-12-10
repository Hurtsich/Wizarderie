# Claude Code adapter: what an agent's session is allowed

- **Tools.** `--tools` restricts the built-in set per role (the researcher adds the web); `--allowedTools`, same
  list, lets them run under `auto`. `--allowedTools` alone restricts nothing (measure below).
- **Account skills** are off: `syncClaudeAiSkills: false` and `--disable-slash-commands`.
- **Shared automatic memory** is off: `autoMemoryEnabled: false`. An agent's memory is its card.
- **Commit trailer** is off: `includeCoAuthoredBy: false` and empty `attribution`.
- **Refused permission.** A `success` turn with `permission_denials` is a failed turn that names the tools; the
  process ends as `ApiError`, even if a later turn of it goes through. A « blocked » end of its own needs the
  core and the engine: a later card. The engine judges a run on the board first (§10.2, step 4): a card
  delivered despite a refusal still ends delivered.
- **`allowed_warning`** is not a limit: only a status that does not start with `allowed` makes an erroring turn
  a usage limit. The plan says « other than `allowed` »; a warning is a limit coming near, not one reached.

The settings above go inline in `--settings`.

## Measure: what the flags leave in a session (Claude Code 2.1.341, 2026-12-10)

An empty `CLAUDE_CONFIG_DIR` and `HOME`, a cleared environment, no login: no model is called, and the
`system`/`init` line still says what the session holds. `-p`, the stream options and
`--permission-mode bypassPermissions` throughout.

| Added to the command | `tools` | `skills` | `memory_paths` |
|---|---|---|---|
| nothing | 23, among them `CronCreate`, `Task`, `Workflow`, `Skill` | 30 | an `auto` folder |
| `--allowedTools` (the worker's six) | 25: the same, plus `Glob` and `Grep` | 30 | an `auto` folder |
| `--tools` (the same list) | those 6 | 30 | an `auto` folder |
| the adapter's worker line | those 6 | 0 | none |
| the adapter's researcher line | 8, with `WebSearch` and `WebFetch` | 0 | none |

The `agents` of the line stay listed in every case; no tool is left to start one.

This ran on the host, outside any sandbox, in a folder under the user's home: the 30 skills and the listed
agents of the first lines are not what a sandboxed agent would get; read only what each flag changes.

`-p` ignores without a word a settings file that fails validation (`claude --help`). « No memory folder » on the
adapter's lines shows the `--settings` object was accepted; a wrong key added later could drop all four settings
silently, so C17's run checks them.

Not shown without a login: the account's synced skills, a call under `auto`, the commit trailer. That is C17's
real run.
