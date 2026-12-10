# Claude Code adapter: what an agent's session is allowed

- **Tools.** `--tools` restricts the built-in set per role (the researcher adds the web); `--allowedTools`, same
  list, lets them run under `auto`. Source: `claude --help` and the CLI reference of 2.1.341, where `--tools`
  limits what is available and `--allowedTools` only allows. No measure of `measures.md` shows it yet.
- **Account skills** are off: `syncClaudeAiSkills: false` and `--disable-slash-commands`.
- **Shared automatic memory** is off: `autoMemoryEnabled: false`. An agent's memory is its card.
- **Commit trailer** is off: `includeCoAuthoredBy: false` and empty `attribution`.
- **Refused permission.** A `success` turn with `permission_denials` is a failed turn that names the tools; it
  ends as `ApiError`. A « blocked » end of its own needs the core and the engine: a later card.
- **`allowed_warning`** is not a limit: only another status makes an erroring turn a usage limit.

The settings above go inline in `--settings`. None is verified by a real session: that is C17's run.
