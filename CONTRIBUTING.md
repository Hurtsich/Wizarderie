# Contributing

## What you need

- Rust through `rustup`: the toolchain is pinned by `rust-toolchain.toml` and installed on first use.
- Node 24 or later and npm.
- git. Python 3 is optional: without it the test of the plug-in given to Hermes is skipped, and
  `scripts/upgrade-fixture.sh` cannot run.
- For the desktop shell only, on Linux, Tauri 2's system libraries (without them `make check` skips the
  shell and says so; the merge's machine has them). Debian and Ubuntu:

      sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev \
        libayatana-appindicator3-dev librsvg2-dev

## Your git identity

The repository is public, and a commit carries your name and address for good. Use a noreply address: GitHub's
is advised (« Keep my email addresses private » in the account's email settings shows it). Set it for this
repository before your first commit, with your own name and number:

```sh
git config user.name "<your name>"
git config user.email "<number>+<login>@users.noreply.github.com"
```

`scripts/public-check.sh`, the last step of `make check`, reads every commit of `HEAD` and refuses:

- an author or committer address, or any address in a message (trailers included, `git@<host>` aside), that is not a noreply one (`…@users.noreply.github.com`,
  `noreply@…`; the reserved `.invalid` and `example` domains pass);
- in a name or a message: a home path, a host of a local network (`.local`, `.lan`…), something that looks like a
  token or a key;
- in a message: a card of a private board (`#` and four digits, or « card #… », « task #… »).

It prints the commit and the field. Rewrite that commit before pushing (`git commit --amend --reset-author`,
or `git rebase -i`). Commits GitHub made itself (committer `noreply@github.com`) are not read
([decision](docs/decisions/2026-12-26-the-public-check-reads-the-commits.md)).

## The gates

| Command | What it does | Last line |
|---|---|---|
| `make check` | `scripts/untracked-check.sh` (no ignored or untracked file under `app/src`, `app/public`, `crates/*/src`, `crates/*/tests`, `docs` or `scripts`, `__pycache__` aside), `cargo fmt --check`, clippy, Rust tests and the tests of the gates, the desktop shell (`make check-app`, **skipped with a note** when Tauri's system libraries are missing), `npm ci` if needed, generated files, TypeScript, ESLint, Vitest, `make docs-check` (`docs/html/` is what its sources give, every page of the guide has its schema and its graph, stands under an entry of the front page, no dead link, no missing or unused picture, `docs/html/` under 5 MB), `scripts/public-check.sh` (tracked files and every commit of `HEAD`, see [your git identity](#your-git-identity)) | `check: OK <sha> in <n> s` or `check: FAILED at <step>` |
| `make build` | the page into `app/dist`, then `cargo build --release -p wzdr` | `build: OK …` or `build: FAILED at <step>` |
| `make e2e` | builds, then the suites `core` (Rust, `crates/wzdr/tests/e2e_*.rs`) and `ui` (Playwright, `app/e2e`); `TEST_ONLY=core` or `ui` plays one | `e2e: OK …`, `e2e: FAILED at build` or `e2e: FAILED <suite>…` |
| `make app` | the page, then `cargo install` of `wzdr` and of the desktop application `wzdr-app` (with `tauri/custom-protocol`: the page is embedded) | |
| `make check-app` | clippy and tests of `app/src-tauri`; asked for by name it **fails**, naming it, when a system library is missing | |

On Linux, the `core` suite also opens the board in a real WebKitGTK view with no screen, when
`python3-gi`, `gir1.2-webkit2-4.1` and `broadwayd` (`libgtk-3-bin`) are installed; without them that
test is skipped and `make e2e` says so in a note.

Each of the three writes its whole output to `.tmp/<name>.log`. `make types` regenerates `openapi.json` and
`app/src/api/schema.d.ts`; `make docs` rewrites `docs/html/` after a change under `docs/` or to a figure; `npm run screens` in `app/`, after `make build`, takes the guide's pictures of the application again (then `make docs`, which reads their sizes into `app/src/components/docs/pictures.json`); `make fmt` formats; `make e2e-families` reads changed paths on its input and says
which suites they call for. The build folder is whatever `CARGO_TARGET_DIR` says.

## The desktop application

`make app` builds it as a user gets it (the page embedded) and installs `wzdr` and `wzdr-app` side by side.

`tauri dev` is for working on the application only: its window is served by Vite on `http://localhost:5173`,
an origin an installed (release) server refuses ([decision](docs/decisions/2026-12-11-strict-cors.md)). It needs
a debug build of the server, on a home and a port of its own so that it does not attach to the installed one:

```sh
export WZDR_HOME=$(mktemp -d)                       # its own board; `[server] port` below keeps it apart
printf 'config_version = 2\n\n[server]\nport = 0\n' > "$WZDR_HOME/config.toml"
cargo build -p wzdr                                 # the debug server, beside the debug application
cd app && npm run tauri dev
```

## The rules a change obeys

- **Rust.** Edition 2024, the pinned toolchain, the repository's `rustfmt.toml`, clippy with `-D warnings`.
  No `unsafe` outside `wzdr-pty` and the two process-group calls of `wzdr-engine`. No `unwrap()` / `expect()`
  outside tests; a file under `tests/` starts with
  `#![allow(clippy::unwrap_used, clippy::expect_used)]`.
- **I/O boundaries.** Each crate does only the I/O of its row in the table « Crates » of
  [`docs/architecture.md`](docs/architecture.md).
  `wzdr-core` takes the time as an argument; only `wzdr-store` opens the database; only `wzdr-git` runs `git`;
  only `wzdr-engine` and `wzdr-app` start a harness.
- **One mutation, one event.** Every change of the board is one transaction in `wzdr-store` that checks the
  rule, writes the change and appends the event. No route and no engine task writes SQL. A read never writes.
- **Rules live in `rules.rs`.** A refusal is a `wzdr_core::Error` variant with one HTTP status.
- **Migrations are append-only.** A merged migration is never edited; a schema change is a new file.
- **The server listens on `127.0.0.1` only.** Every route but `GET /api/health` and the sign-in (`POST /api/session`) needs a credential — `Authorization: Bearer <token>`, or both halves of a page's session, the cookie **and** the header: the browser sends the cookie to every port of the host, so a route that took it alone would open to any local server ([security](docs/security.md#a-pages-session)); a foreign `Origin`
  or `Host` is refused.
- **Generated files are committed and compared.** `openapi.json` and `app/src/api/schema.d.ts` come from
  `make types`; the front takes API types from `schema.d.ts` only.
- **The three ends of a run** — succeeded, failed, stopped — move the run alone, never the card. Commits and
  comments stay, the worktree is left as it is, the run's token is revoked, its sandbox and `tmp/` are gone.
- **Language.** Code, comments, documentation, commits: English. Every string shown to a user goes through the
  catalogue (`t()` in the front, `wzdr_core::text` for the reasons, `tr!` / `pick` in the command line, whose
  `--help` has its French in `crates/wzdr/src/text/help.rs`). The front has two, `en.json` and
  `fr.json`: a new key goes in both, and a test compares them
  ([decision](docs/decisions/2026-12-11-interface-languages.md)).
- **Nothing of an installation.** The repository is public: no path of a machine, user name, token, host name
  or private project's name, anywhere. Tests use temporary folders.
- **Nothing leaves the machine by itself.** No push, pull request or outside call without a gesture of the user.
- **Secrets.** A token is stored hashed, printed once, never logged. The tool never writes a harness's
  credential anywhere.
- **Dependencies** are pinned once, with a line of reason in
  [`docs/decisions/2026-12-10-dependencies.md`](docs/decisions/2026-12-10-dependencies.md). A new one is asked
  for first, and comes with its own decision file.
- **Decisions.** A significant choice is one file `docs/decisions/<date>-<slug>.md` in the same commit.
- **Tests** run offline and without a real harness. A test that needs the sandbox program skips only under
  `WZDR_ALLOW_NO_SANDBOX=1`.
- **Scope.** A change touches the files its card lists.
- **Docs with the code.** A changed table, event, route, command or rule updates its page in the same commit
  ([`docs/README.md`](docs/README.md) says which).

Commits are small, their subject in the imperative, the *why* in the body.
