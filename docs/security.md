# Security

A headless agent runs in a sandbox. The sandbox is there for two things: an agent's mistake cannot damage
what is not its card's — the repository, the user's files — and an agent cannot read the user's secrets.
It is **not** a defence against a determined hostile program that has network access; « What is left open »
below says why. The lead is not sandboxed: it runs on the host, like any interactive session of its harness.

## What an agent sees

The sandbox starts from nothing and is given paths one by one. Inside, every path is the host's own path:
nothing is renamed, except the temporary folder, the home, and the two programs under `/opt`.

| Path | Access | Note |
|---|---|---|
| `/usr`, `/etc`, and `/bin` `/sbin` `/lib` `/lib64` as the host has them | read | the system, so that programs run |
| `/proc`, `/dev` | fresh | the sandbox's own processes and devices, not the host's |
| the home folder | **absent** | an empty folder at `/home/agent`, which is `HOME`; it lives in memory and is gone with the run |
| the card's repository | read | each `.env*` file at its root reads empty (on macOS: cannot be read). **A project's other repositories are not mounted, read-only or otherwise**: each mount is a root whose `.env*` files must be masked, and what an agent needs of another service is in its card or the specification |
| the card's worktree | read-write for a work run | a review run gets a worktree of its own, thrown away after it, and cannot write the author's |
| the card's object store, its branch and its worktree's entry in `.git` | read-write for a work run | what a commit on the card's branch needs, and no more |
| the other cards' object stores (`<home>/objects`) | read | their commits can be read, never written (below) |
| the run's context folder | read | the prompt and the skills |
| the run's temporary folder | read-write, as `/tmp` | removed when the run ends |
| the run's `steer` folder, for a harness that is told through a file | read-write, at its own path | the one folder of a run its session may write: the inbox the board appends to, which the session's plug-in renames in (`docs/harnesses/README.md`) |
| the card's work folder | read-write | |
| the project's deliverables | read | |
| `/opt/wzdr/bin/wzdr` | read | the command line, first in `PATH` |
| what the harness declares | as declared | its program and its state folder |
| what the configuration adds (`[[sandbox.mount]]`, `[sandbox.env]`) | as declared | toolchains and caches |

Everything else of the machine is absent. A folder above a mounted path exists, empty but for the branch
that leads to that path: an agent can learn the name of the user's home folder, not what is in it.

The environment is cleared and rebuilt: `PATH`, `HOME`, `LANG`, `TERM`, the tool's own `WZDR_*` variables,
git's, the harness's, and `[sandbox.env]`. Nothing of the server's environment is inherited. No value of it
is written on a command line: on the host, a command line is read by every user (`ps`,
`/proc/<pid>/cmdline`), an environment by its owner alone — and this one holds the run's token, and the
harness's when the harness takes it from a variable (« Linux » and « macOS » below say how it gets in).

Toolchains usually live in the home folder, which the sandbox hides: the configuration names what to let
in. A credentials file of a toolchain is never one of them.

### What is left open

Said plainly, so that nobody finds out by accident:

- **The network is all or nothing.** A role's network is `host` or `none`. With `host` the agent reaches the
  internet **and every service that listens on the host's loopback** — that is how it reaches the board, and
  it holds for a development database or any other local server the user runs. It can also **listen** there:
  a « preview » an agent links from its card is a server of its own, which your browser visits (« A page's
  session » below says what it is sent, and why that opens nothing). With `none` it has no network
  at all, the board included: usable only with a harness that needs none — and the three real ones need it.
  There is no allow-list of hosts. This is accepted, knowingly: it is the one
  place where the sandbox is weaker than it reads. A third value — the harness's API, the board and a list of
  hosts — was measured before anybody designed it, with the three harnesses under the sandbox
  (three candidates, one recommended), and is not built yet. Until then, do not run agents on a machine whose
  local services you would not show them.
- **A socket in a mounted folder is reachable, whatever the network.** A Unix socket is a file: `none` does
  not close it. Never mount a folder that holds one (a container engine's socket, an agent of the desktop).
  The tool itself mounts the resolver's file alone for that reason (« Linux » below).
- **A card reads the other live cards' commits.** The cards' branches share one folder, so each card's
  private store is shown to the others, read-only: without it, `git log --all` fails on a branch whose
  objects are missing, and every git command prints an error. The repository's alternates file names those
  stores. Nothing of another card can be written there.
- **The harness's credential is inside the sandbox.** The harness runs there, so its login is there, and the
  agent's shell can read it. What the sandbox keeps out is everything else of the user: the home folder, the
  other credentials, the user's own configuration and history of that harness. The tool uses a login made
  for it, never the user's own: it can be revoked without touching the user's.
- **The folder of the card branches is shared.** An agent commits on its card's branch, and the folder that
  holds that branch holds the other cards' branches: an agent can move or delete *another card's* branch. It
  cannot make that reach the main branch — a merge takes only the commit that was validated — and it cannot
  remove an object of the repository. A deleted branch is restored from its reflog
  (`git branch card/<id> <sha>`); its commits are still in that card's object store.
- **An agent with the network can send out what it can read**: the repository, its worktree, the harness's
  credential. The sandbox bounds what a mistake can touch; it does not make a hostile program harmless.
- **A project's check command runs the branch's code.** The merge queue runs it in a sandbox — the merge's
  own worktree to write in, the repository to read, no harness credential, no git path writable — but with
  the network: it can send out what it reads, like an agent. The command itself is a setting of the board
  that only you change; a branch cannot weaken its own gate.
- **Your repository's git hooks run in the agent's sandbox** when the agent commits: the repository is
  mounted with its `.git/hooks`. The tool's own git, on the host, runs no hook and no file monitor — a hook
  of yours does not run when a card is merged.
- **A run's log holds whatever the agent printed**, a secret it read included. It is the harness's stream as
  it came, kept under `<home>/runs`, readable by you alone, served by the API to you and to the lead only,
  and removed after `runs.keep_days` (30 by default). The tool itself writes no harness credential anywhere —
  not in the database, an event, an error or a log line of its own.
- **A run's processes show on the host**, to the host's other users too: their names and their command
  lines — the sandbox's own with every path it mounts, the harness's with its arguments, the commands an
  agent types. So a secret is never an argument: the tool passes none, and one that an adapter or the
  configuration has to hand over goes in a variable. The environment of those processes is read by the
  user who runs the tool, and by root — like the tool's own files.

## What each harness's sandbox holds, and its credential

The table of « What an agent sees » ends on « what the harness declares ». This is that row, for the three
harnesses the tool runs; each one's page says how it was measured, and on which version.

| | Claude Code | Hermes | `agy` |
|---|---|---|---|
| The program, read-only | `claude`, at `/opt/claude/claude` | the three folders of the installation — the code, `installs`, `tools` — at their own paths, **never the folder that holds them**, which is also the user's own home of Hermes | `agy`, at `/opt/agy/agy` |
| The tool's own folder for it, read-write | `<home>/harness/claude-code` | the **card's** home and install state, `<home>/harness/hermes/cards/card-<id>`: one home a card, made at its first run, removed with its worktree | `<home>/harness/agy/home`: its three state folders, at the sandbox's own home |
| Written for the run, read-only | nothing: its first message goes by its input | `<run>/harness`: the prompt's file | `<run>/harness`: the prompt's file, the plug-in, the shell's start file |
| Told while it works through | its input | the run's `steer` folder, read-write | the run's `steer` folder, read-write |
| **Its credential** | the dedicated login's file, `.credentials.json`, in the tool's folder — or a long-lived token, handed in a variable | the provider's key, **a file of the card's home** (`.env`, or `auth.json`), copied from the tool's own home of Hermes at the card's first run and again when it changes there | the sign-in's token, a file of the tool's folder (`.gemini/antigravity-cli/antigravity-oauth-token`, 0600), which `agy` renews in place |
| What is it to the provider | a subscription's login, or a token of one | a key the provider bills by the token | a sign-in whose five-hour and weekly windows are **shared with every other `agy` session of that account** |
| Page | [`harnesses/claude-code.md`](harnesses/claude-code.md) | [`harnesses/hermes.md`](harnesses/hermes.md) | [`harnesses/agy.md`](harnesses/agy.md) |

Four things hold for the three:

- **The credential is in the sandbox, and the agent's shell can read it** (« What is left open »). It is one
  made for the tool — `wzdr harness login <id>` —, never the user's own: revoking it touches nothing of the
  user's. For Hermes it is a provider's key: an agent that sends it out spends on that key until it is
  revoked, so give the tool a key of its own, with a ceiling where the provider offers one.
- **Nothing of the user's own harness is mounted**: not its home, its sessions, its memory, its skills, nor —
  for Hermes — the folder its installation shares with the user's home of it. The tool writes nothing there
  either: what a session needs switched on in the user's own configuration is shown as lines to add (the
  lead on Hermes), never added.
- **No socket of the host enters the sandbox**: no session bus, no keyring, no socket of a container engine,
  no gateway of the user's. Hermes's own gateway is started **inside** the sandbox by its client and ends
  with the run; `agy` keeps its sign-in in a file because a keyring would need the session's bus. A harness
  that could not work without such a socket would run outside the sandbox or not at all, by your own word
  (`wzdr role set <name> --sandbox off`, below).
- **An agent sees the repository of its card and no other.** A project's other repositories, another
  project's, the state another harness keeps: none is a path of its sandbox. Scenarios S21 and S27 of
  `crates/wzdr/tests/e2e_org.rs` read a run's sandbox on the host's own list of processes and find none of
  them there.

Outside the sandbox (`--sandbox off`) a harness is the user's own installation again: `agy` then runs on the
user's own state and sign-in, and a card's Hermes gateway outlives its client by eleven minutes
([`harnesses/hermes.md`](harnesses/hermes.md), « A run without a sandbox »).

## Without a sandbox

- **A machine with no sandbox starts nothing that asks for one.** The reason on the card says what is missing
  (`wzdr why <id>`, `wzdr doctor`). There is no silent fallback.
- **The escape hatch is yours alone**: `wzdr role set <name> --sandbox off`. Every run of such a role sees
  your whole machine with your rights, like the lead. It is marked on the run, journaled (`run.unsandboxed`)
  and told to the lead; Claude Code then runs in its permission mode `auto` instead of the sandbox's
  « anything goes ».
- **A merge has no escape hatch.** It reads the author's worktree and runs the project's check command, and
  does both in a sandbox only. On a machine with none, validated cards stay `done` and are merged when the
  machine has one.

## Git on the host

An agent can write in its worktree and in that worktree's entry of `.git`, and can turn either into a
repository whose configuration names a program. A git command run there by the host would run that program
with your rights, outside any sandbox (measured). So the tool **never runs
host git in a folder an agent could write**: what it needs to know of a card's branch it reads from the
repository's root, by commit id; the one command that must run in an agent's worktree — « is it clean? » —
runs in a sandbox; the merge works in a worktree of its own; and a worktree is removed by deleting its
folders, not by a git command that looks inside. What is left to you: **do not run git yourself in
`<repo>/.worktrees/card-<id>`** while you do not trust what the agent did there. Read a card's work from the
repository's root instead (`git log card/<id>`, `git diff main...card/<id>`).

## What the tool sends out

A project that merges `local`, the default, sends nothing anywhere. One that the user switched to
`pull_request` ([the merge queue](workflow.md#a-merge-by-pull-request)) sends, with your own git access and
your own login of `gh`, the tool holding neither:

- **the card's commits**, pushed to `origin` in a branch `card/<id>-…`; the branch stays on the forge after
  the merge unless the forge is set to delete it;
- **the card's title and description**, as the title and body of the pull request — anybody who reads the
  repository reads them. A `#12` or an `@name` in them means on the forge what the forge makes of it: a link,
  a notification.

The check command ran on the branch as rebased when the pull request was opened, not on what the forge merges
later. A squash done by the forge is signed with the account's address, as the forge is set. A user name or a
token written in the address of an `https` remote is not passed to `gh`, whose command line other users of the
machine could read.

## Linux

The sandbox is [bubblewrap](https://github.com/containers/bubblewrap) (`bwrap`), which needs no privilege:
it relies on unprivileged user namespaces. The tool looks for `bwrap` in `PATH` — never in the current
folder — and then proves that it runs by starting `true` in a minimal sandbox: some distributions install
the program and forbid the namespaces. With no sandbox that runs, a role that asks for one starts nothing,
and the reason says what is missing; there is no silent fallback. `wzdr setup` stops there and gives the
repair: the package, or the setting of `/proc/sys` that is in the way (`kernel.unprivileged_userns_clone`,
`user.max_user_namespaces`, `kernel.apparmor_restrict_unprivileged_userns` — the last one lifted for every
program, where an AppArmor profile for `bwrap` alone is narrower).

The command, built by `wzdr-sandbox` from a specification:

    bwrap --unshare-all [--share-net] --die-with-parent --new-session --clearenv --args <fd> \
      --proc /proc --dev /dev --tmpfs /home/agent --bind <run tmp> /tmp \
      <read-only mounts, the system first> <read-write mounts> <masked files> \
      --chdir <worktree> -- <program> <arguments>

| Part | What it gives |
|---|---|
| `--unshare-all` | namespaces of its own: mounts, processes, users, IPC, host name, and the network unless `--share-net` follows |
| `--die-with-parent`, the process namespace | the whole tree of a run dies with what started it — nothing an agent launched outlives its run. « What started it » is a thread: a sandbox whose spawning thread ends is killed, the process still alive (measured). **But for a window at the sandbox's own start** (below) |
| `--new-session` | no terminal to push keystrokes into |
| `--clearenv`, `--args <fd>` | the environment is the specification's, plus `PWD`, which bubblewrap sets to the working directory. Its variables are not on the command line: bubblewrap reads one `--setenv` for each from the descriptor `<fd>` (below) |
| `--tmpfs /home/agent` | the empty home |
| `--ro-bind`, `--bind` | a read-only mount, a read-write one |
| `--symlink` | a path already visible, shown at a second place (below) |
| `--ro-bind <an empty file> <file>` | a file that reads empty: the empty file is written beside the run before it starts |

Three rules of the builder are worth knowing when a mount is added:

- **Order.** Read-only mounts are applied before read-write ones, each group in the order given: a
  read-write folder inside a read-only one works (the worktree inside the repository). A mount that would
  cover one applied before it is refused, with the two paths: the same place twice, a parent listed after
  its child, a read-only folder inside a read-write one, anything over `/proc`, `/dev`, `/tmp` or the home.
- **One view of a file, where it can be.** A read-only mount whose host path already shows at that same
  path in the sandbox becomes a link to it instead of a second mount. That is how `/bin` is the link to
  `/usr/bin` it is on most hosts. It is not a guarantee: a mask covers a path, not a file, and a folder
  mounted at a second place that is not such a link — read-write, or listed before the first — shows its
  files unmasked there.
- **Paths are checked first.** A relative path, a path with `..`, a host path that does not exist: refused
  before anything starts.

**A sandbox whose launcher dies at the instant it starts it is not killed.** bubblewrap sets
`--die-with-parent` in each of its processes as that process starts; set when the parent is already dead, it
kills nothing. Measured: of twenty sandboxes whose launcher ended at once after starting them, twenty were still
running; of twenty whose launcher ended half a second later, none. The window is the few milliseconds
bubblewrap takes to start, and what would have to die in it is the server itself, killed outright — a
`wzdr stop` ends its runs first, and a run's own end signals its whole process group. What such a death
would leave is read from the code, not measured: a sandbox that runs until its program ends, held to no run
any more, whose token stays good until the next start closes the run, and which shows among the host's
processes with the run's folder in its command line. How wide the window is exactly, and what would close
it, is not measured either.

**The environment goes in through a descriptor.** Written as `--setenv <name> <value>` on the command
line, each value — the run's token among them — was readable by any user of the host for as long as the run
lasted (measured: `/proc/<pid>/cmdline` has mode 444, `/proc/<pid>/environ` 400). So the variables are
written to a file that exists in memory only, and bubblewrap is given its descriptor by number: `--args
<fd>`, placed after `--clearenv`. That descriptor is open in the one bubblewrap it was made for — closed in
every other program the server starts — and bubblewrap closes it once read, before it starts the program
(measured with 0.11.0). `wzdr-sandbox` builds the command itself (`Wrapped::command`); the bare argument
list holds `<fd>` in place of the number, and bubblewrap refuses to start on it (« Invalid fd »): a
launcher that skipped that step starts nothing, rather than a sandbox without its environment.

The system's part is read from the host: `/usr` and `/etc`; `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64`,
`/libx32` as links or as folders, whichever the host has; and, when `/etc/resolv.conf` is a link that
leads out of `/etc` (systemd-resolved keeps it under `/run`), **the file it leads to, alone**. Its folder
also holds the resolver's socket: with the folder mounted, a sandbox without network still had names
resolved by the host — measured, and a way out for data. The price: a resolver's file replaced while a run
lasts is seen by the next run only. A host that keeps its system elsewhere (`/nix`, `/gnu`) names it in
`[[sandbox.mount]]`.

## macOS

**Experimental, not verified.** The profile below is generated and compared with a reference file; no Mac
ran it while this was written. `wzdr doctor` says so on a Mac (`sandbox.experimental` in `--json`).

The sandbox is seatbelt: `sandbox-exec -f <profile>`, the same specification written as a profile —
`(deny default)`, a read rule for each read-only path, a read and write rule for each read-write path, the
temporary folder and the home, a denial for each masked file, `(allow network*)` or `(deny network*)`.

macOS has no mount namespace, and four things follow:

- **A path is where the host has it.** A mount at another path than its own is refused; the command line
  and the harness's program are used where they are installed.
- **What must be absent is denied, not hidden**, and only its content. Any path's metadata — that it
  exists, its size, its dates — can be read: reaching a file takes the right to look at each folder above it.
- **The temporary folder is named by `TMPDIR`**, and the home is a real folder made for the run.
- **`sandbox-exec` neither clears the environment nor changes directory.** A shell moves to the working
  directory; the environment is the one `sandbox-exec` is started with — the specification's variables and
  nothing else, set on its process, never written on its command line (as on Linux, and for the same
  reason). Unverified, like the rest: macOS may drop the `DYLD_*` variables on the way, since
  `sandbox-exec` and the shell are protected programs of the system.

Two more things are weaker on macOS than on Linux, and unverified like the rest:

- **A delivery checks its source in two steps.** `wzdr deliver` copies a file of the card's folders with
  your rights, into a folder agents read. On Linux the server checks the file it has opened, by the path
  the kernel gives for it. macOS has no such path within the tool's rules: the server checks the path,
  opens the file, then checks that the path still leads to the same file. A folder swapped for a link in
  the instant between could have a file from outside the card copied. The window is narrow, not closed.
- **Where Claude Code keeps a login on macOS is not measured.** The dedicated login may live in the
  system's keychain rather than in the tool's folder, out of a sandbox's reach; the long-lived token
  (`token_file`) is the mode to try first there ([`harnesses/claude-code.md`](harnesses/claude-code.md)).

The checklist to run on a Mac is [`macos.md`](macos.md). Until it has been run, a Mac counts as a machine
whose sandbox is not proven.

## Tokens and origins

The server binds `127.0.0.1` only (`bind` refuses any other address). All HTTP routes carry two guards:

- **Bearer tokens, or a page's session.** Every route under `/api` except `GET /api/health` and
  `POST /api/session` (the sign-in) requires `Authorization: Bearer <token>` — or, from a browser page, the
  **two halves** of the session that route gives it (« A page's session », below) — missing, unknown, or
  revoked credentials answer `401 unauthorized`. Each token is 32 random bytes encoded as hex and stored
  only as its SHA-256 digest in `tokens`:
  - **user** (`<home>/token`, mode `0600`) resolves to `Actor::Human`;
  - **lead** (`<home>/lead.token`, mode `0600`) resolves to `Actor::Lead`;
  - **run** (`WZDR_TOKEN` in the agent's environment — never on a command line, « What an agent sees ») is
    issued when a run is claimed, resolves to `Actor::Agent` for that run and card, and is revoked when the
    run ends.
  Because the sandbox hides the user's home folder, an agent cannot read `<home>/token` or `<home>/lead.token`.
  The lead runs on the host as the user's own interactive session, so separation between lead and user is a
  journaled rule rather than a filesystem boundary: the lead *could* read your token file, and what it does
  under its own name — a validation by delegation, for one — is in the journal with that name.
  In a plain browser the page is signed in by `wzdr open`, or by what you type (the code it shows, or
  your token): it receives a session and never the token itself.
- **No token in an address.** An address ends up in a history, a process list, a screenshot. `wzdr open`
  asks the server (`POST /api/session/codes`, the user alone) for a code of 50 random bits that stands for
  your token; the browser is handed `#code=…`, the page removes it from the address at once and trades it
  (`POST /api/session`, no token) for a session. The code works once, for two minutes, and lives in
  the server's memory only: nothing is written, and a restart forgets it. Nothing the tool prints carries a
  token in an address. What remains: on a shared machine, another user who reads the browser's command line
  in the instant before the page spends the code could spend it first — the page then says the code was
  refused.
- **Origin, Host, and CORS checks.** Every request — including `GET /api/health` and the embedded web UI — is
  rejected with `403 forbidden` if its `Host` header is not `127.0.0.1:<port>` or `localhost:<port>`, or if
  an `Origin` header is present and is not one of `http://127.0.0.1:<port>`, `http://localhost:<port>`,
  `tauri://localhost`, `http://tauri.localhost`, or (in debug builds only, never release) `http://localhost:5173`.
  Preflight `OPTIONS` requests from an allowed origin are answered (`204`) without a bearer token, echoing
  the exact `Origin` in `Access-Control-Allow-Origin` (never `*`) along with `Vary: Origin`. This blocks
  cross-origin requests from browser tabs and DNS rebinding while letting the desktop shell reach the API.

### A page's session

A browser page is signed in by a **session**, which every tab of that browser shares
([decision](decisions/2026-12-24-a-session-cookie-shared-by-the-tabs.md)). `POST /api/session` (a code of
`wzdr open`, spent, or a token typed by hand) opens it in the server's memory and gives the browser two
secrets of 32 random bytes, neither of them the token:

- **the cookie**, `wzdr_session_<port>`: `HttpOnly` (no script reads it — `document.cookie` is empty),
  `SameSite=Strict` (no other site sends it), `Path=/`, no `Domain` (host-only), no `Max-Age` (the browser
  forgets it when closed). Its name carries the port so that two boards of `127.0.0.1` keep separate sessions;
- **the proof**, in the answer's body: the page keeps it in `localStorage` and sends it in the header
  `Wzdr-Proof` of every request, the live stream included. It is never in an address.

**A request that has one without the other is refused, `401`, on every route that asks for a credential**
(`GET /api/health` and the sign-in itself, `POST /api/session`, stay public). The server keeps the SHA-256
of both; a restart forgets every session and the page asks to sign in again. At most 64 are open at once: past
that the oldest gives way — those of the same token first — and its streams stop with it.

**What the cookie does not protect, and why there is a second half.** A cookie belongs to a host, not to a
port: the browser sends it to **any server of `127.0.0.1`**, on any port, that a link or an address leads to.
`HttpOnly` and `SameSite` change nothing to that. Such a server is not only yours: **an agent whose role has
the network can listen on the host's loopback** (« What is left open », above), serve a « preview », and link it
from its card. It receives the cookie, and no guard on `Origin` stops a program that sends no `Origin`. The
proof is what it lacks: `localStorage` belongs to one origin, port included. `app/e2e/session.spec.ts` plays it
in a browser — a click on the link, the address typed — and sends back all that server received: a read, a
write, the stream and the sign-out answer `401`.

**What the proof does not protect.** A script that ran in the page would read it, and act as you while the
page is open; it would not get the cookie, so what it carried away would open nothing elsewhere. The next
section says why no script of an agent runs there.

Four rules keep the two halves apart, and yours:

- **Another origin reads and writes nothing.** Another port of `127.0.0.1` is another *origin* and the same
  *site*: a page of it does have the cookie sent with its requests, and gets `403 forbidden` with no
  `Access-Control-Allow-Origin` when the browser names its origin, `401` for want of the proof when it does not.
- **The page has one address**, `http://127.0.0.1:<port>`; `localhost` is redirected there. A browser tries
  `localhost` on `[::1]` first, where another program can listen on the same port while the board runs: a
  session kept for that name would be that program's to take.
- **No page shows the board in a frame**: the page's files answer `Content-Security-Policy: frame-ancestors
  'none'` and `X-Frame-Options: DENY`. In a frame of another port the board would be signed in, under a page
  that chooses what you believe you click on.
- **Nothing opens by the cookie alone, a file included.** The page fetches all it shows, header and all; it
  opens no image, no download and no deliverable by a bare address. The one route that needs it, a
  delivered file's, takes a ticket good once (below), not the cookie.

## A delivered file

A deliverable was written by an agent and is served by the origin of the page and of the API: opened as an
ordinary page, an HTML one would read the session's proof and act as you. `GET /api/deliverables/{id}/file`
answers, refusals included, with

```text
Content-Security-Policy: sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Cache-Control: no-store
```

`sandbox` with no allowance makes the document one of an opaque origin: no script, no form, no window of its
own, nothing of the board's storage. `default-src 'none'` lets it load nothing: it shows its own styles and the
pictures and fonts written inside it, so a page that links a picture beside it shows without that picture.
HTML, PDF, raster images, and text and Markdown (as `text/plain`) are shown; everything else, SVG included,
is downloaded (`Content-Disposition: attachment`).

- **What may be opened.** The route takes the number of a row of the record, never a path. The file must be a
  regular file inside the project's `deliverables/`, links followed: otherwise `404`. A replaced version is
  looked for in the `versions/` folder it was moved to; when the folders there do not match the record (a file
  removed by hand), it is `404` rather than another version.
- **Who.** You and the lead. An agent reads its project's deliverables where its sandbox shows them.
- **A tab of its own.** A navigation sends no header, so the page first asks `POST /api/deliverables/{id}/ticket`
  with its credential and opens the address it is given: a ticket of 32 random bytes, for that one file, good
  once and for 60 seconds, kept in memory. No token is ever in an address. The desktop application hands that
  address to your browser; as for a code of `wzdr open`, another user of a shared machine who reads the
  browser's command line first could spend it, and see that one file.
- **What is left open.** A link you click inside a delivered page goes where it says.

**Signing out** (`DELETE /api/session`) closes the session in the server's memory, clears the cookie and the
proof, and stops the streams at once: every tab of that browser lands on the sign-in screen. A browser has one
session: signing in again closes the one it replaces. The desktop shell is untouched: its token travels over
Tauri IPC.

**What remains.** A program of yours, outside any sandbox, can read `<home>/token`: none of this is against it.
One that takes the board's port while the server is **stopped** is the page's origin for the browser, and gets
both halves of a session that no server knows any more. A session has no rights of its own: it stands for the
token that asked for it, and a revoked token (a run's) stops it at the next request. The `#token=…` hash the
test rigs use is for them alone; nothing the tool prints writes such an address.

A server of another port can also **set** a cookie of the board's name, over yours: that opens nothing, and asks
you to sign in again (measured). It is a nuisance, not a way in.

## What an agent can show you, and what it cannot read

The page acts for you, and what it draws comes in part from agents: a card's comments, a request's form.
Two rules keep the first from the second.

**No page is written by an agent.** What an agent or the lead sends is data — a comment, a request's form —
and the application draws it. Nobody writes HTML, and nothing an agent wrote runs in the page: a page of its
own served by the board would run where your session is kept, and one shown in a frame could not be given the
header the session's proof travels in. So a request's page is the same component for every request, drawn from the
stored form.

What a form may hold (`RequestForm`, checked when the request is asked, refused once with every problem):

| Part | What it is | Limits |
|---|---|---|
| the question | one line of text | 300 characters |
| the context, the reason of a recommendation | Markdown | 20 000 characters each |
| options of a decision | an id, a label, what it implies, pros, cons, « recommended » | 2 to 5, exactly one recommended; the id `none` is the board's |
| steps, criteria, pros, cons | lists of text | 12 items a list, 500 characters an item |
| fields | an id, a label and a kind: `text`, `long`, `number`, `check`, `choice` (2 to 8 options) | 12 fields |
| links | a text and an address that starts with `http://` or `https://` | 8 links |

No file, no image, no script, no style. Markdown — a form's context, a card's description, a comment — is
drawn without raw HTML (a tag is shown as text), a `javascript:` address is dropped, and an image is shown as
a link: the page fetches nothing an agent named. Every link — a form's `links` or one written in Markdown — opens outside the page,
with no referrer, and only an `http` or `https` address is one (« Links in a written text », below). An answer names the form's own ids:
an option or a field the form does not have is refused (400), never ignored.

**What is yours is not served to an agent.** A run's token reads the board — cards, comments, requests, runs,
the journal of events — and is refused (403) what is the user's and the lead's alone:

| | A run's token |
|---|---|
| the home page's data (`GET /api/home`): what waits for you, the answers given, the sessions | 403 |
| the logbook (`GET /api/logbook`) | 403 |
| the notepad (`/api/notes`): reading, writing, making a card of a note, discarding | 403 |
| marking mentions read (`POST /api/mentions/read`) | 403: the user alone |
| answering a request | 403: the user alone, the agent that asked it included |
| marking an answer applied | its own card's requests only |
| asking a request or a gesture | from its own card only |
| a run's log, its own included; the lead's inbox | 403 |
| a project's specification | reads it (the current text is a file of its run's context too); saving a version is 403 |
| a project: archiving it, linking it, adding a repository to it, changing its description or status | 403 |
| the repository of a card, its own included | 403: the user or the lead, and only while the card has not run |
| the state of the installation (`GET /api/setup`) | 403, before any harness's status command is run |

**A note is never in the journal.** Agents may read the journal (`GET /api/events`), so an event about a note
carries the note's id and no word of it; the page reads the notes again instead of patching them from the
stream. One thing follows from what a note is for: **a note you make a card of becomes that card's title and
description**, which every agent reads like any card's. A comment that names you (`@user`) leaves a row with
its first 200 characters for the home page; the comment itself was already readable by every agent.

Scenario S16 of `crates/wzdr/tests/e2e_human.rs` plays the refusals with the token of a run at work, and
scenario S27 of `crates/wzdr/tests/e2e_org.rs` the last four rows. Adding a repository names a path of the
machine: the route judges the actor before it reads the disk, so an agent's 403 says nothing of what the
path holds.

## Links in a written text

What a card changes is read by the user and the lead alone (an agent's token is a 403: it would read another
project's code), with git's own external programs off, and drawn as text: a file's name, a commit's subject or a
line holding a tag shows the tag. The characters that draw nothing or turn a text around (controls, bidirectional
marks, spaces of no width) are written as their code, `⟨U+202E⟩`, in the changes and in a run's thread, its raw
log included. Text copied from there carries the codes; `wzdr run log <id>` gives the lines as they are kept.

A link written in Markdown (`MarkdownText`) or in a form (`RequestView`) opens outside the page
(`target="_blank"`, `rel="noreferrer noopener"`) and only an `http` or `https` address is one (GC19): a `mailto:`,
a `file:`, a relative path or any other scheme is drawn as plain text, so a click never makes the desktop
shell's window leave the application. In the desktop shell, `target="_blank"` alone does nothing: the page hands the click of such a link to the shell's `open_external` command, which re-checks the address (`http`/`https`, no space or control character) and gives it to the system's opener (`docs/decisions/2026-12-21-a-link-opens-through-the-shell.md`). An image is drawn as such a link, never fetched.

## The lead

The lead's terminal lives inside the desktop shell (`wzdr-app` + `wzdr-pty`), never on a network socket or
local WebSocket: PTY bytes and keystrokes travel exclusively over Tauri IPC (`lead_start` channel,
`lead_write`, `lead_resize`, `lead_stop`).

- **Capabilities.** `app/src-tauri/capabilities/default.json` grants the `main` window only the six
  application commands (`server_info`, `open_external`, `lead_start`, `lead_write`, `lead_resize`, `lead_stop`), with no
  filesystem, shell, or HTTP plugin permissions.
- **CSP and token delivery.** The user token from `<home>/token` is passed to the page over IPC by
  `server_info`; `app/src-tauri/tauri.conf.json` restricts `connect-src` to `'self'`, Tauri IPC, and
  `http://127.0.0.1:*`.
- **The environment of the terminal.** The terminal is a terminal of the user's session: its command starts
  in the application's own environment — the user's `PATH`, `HOME`, and the harnesses' own variables —,
  with the launch's variables set over it (`launch_env`, `app/src-tauri/src/lead.rs`). A variable whose
  name or value is not text is left out. **The only token there is the launch's**: `WZDR_TOKEN` is never
  inherited from the application's environment, so the lead's session carries the lead's token and the
  assistant none — the assistant is the user's command and reads the user's token in the tool's home, as
  any command typed in a terminal does. `wzdr-pty` still gives its child exactly what it is handed; what it
  is handed is built in the shell, by that one function, and nothing of it crosses the API.
- **Reading the installation.** `GET /api/setup` runs each harness's own status command (an exit code, never
  a credential), so the route judges the actor first: an agent gets a 403 and no probe starts.
