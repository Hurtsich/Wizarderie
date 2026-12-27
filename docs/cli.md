# Command line

`wzdr` is the server and what everybody acts through. A command is one request to the [API](api.md);
who may do what is decided there, by the token (see [Workflow](workflow.md)).

## Every command

`wzdr [--json] [--url <u>] <command>`

| Flag | |
|---|---|
| `--json` | the API's JSON on stdout, one document and nothing else, as it was received; an error is the API's error object on stderr |
| `--url <u>` | the server to talk to |

Without `--url`, the client reads `WZDR_URL`, else the port in `<home>/server.json`. Without `WZDR_TOKEN`
it reads the user's token in `<home>/token`. `<home>` is `WZDR_HOME`, else the platform's data folder
(`~/.local/share/wzdr` on Linux). A text given as `-` is read from standard input.

`WZDR_LANG=fr` (any value whose first tag starts with `fr`) puts the command line in French: `--help`, the
usage errors, its own sentences and lines (the `message` of an error under `--json` included), and the refusals of the server it asks for in French (`Accept-Language`,
[API](api.md)). The default is English, and agents set nothing. What stays English even then: what a harness reads
(the lead's hooks and the board's digest), the documents, keys and codes of `--json`, the words one types back (commands, flags, columns,
priorities, verdicts, ids, settings) and what the server composed (the details of `setup`,
`doctor` and `ops`, and those a reason for waiting holds, beside a freeze's reason as written). The lead started by the desktop application does not get the variable. Decision: [interface languages](decisions/2026-12-11-interface-languages.md).

| Exit code | |
|---|---|
| 0 | done |
| 1 | refused: by a rule, or by what the machine says |
| 2 | usage: a command, a flag or a value that does not exist |
| 3 | the server does not answer |
| 4 | timed out (`wait`, and a server that does not stop) |

## For the user

The server and the machine:

| Command | |
|---|---|
| `wzdr serve [--port <n>] [--detach]` | run the server on 127.0.0.1; `--detach` returns once it answers and writes `<home>/server.log` |
| `wzdr stop` | stop it: the runs end first; leaves `<home>/stopped`, so an open desktop window does not restart it (`wzdr serve` lifts it) |
| `wzdr status` | health and dispatcher; with `--json`, one document `{health, dispatcher}` |
| `wzdr doctor` | the sandbox and its self-test, git (and, in a repository, whether git has an identity for its commits: a guessed one is said), each harness, the toolchains to mount (on macOS it says the support is experimental); exit 1 when the sandbox does not run |
| `wzdr token` | print the user's token, for a script (the page needs `wzdr open` instead) |
| `wzdr open` | open the page in your browser, signed in. The server gives a code good once, for two minutes; the browser is handed an address with that code (`#code=…`), never the token, and the page trades the code for a [session](security.md#a-pages-session) — a new tab of the same browser opens signed in, and signing out closes them all. It prints the bare address and the code to type when the browser does not show it (with `--json`, `{page, code}`). The server must be running |
| `wzdr backup` | copy the board into `<home>/backups/wzdr-manual-<instant>.db` and print the file's path (with `--json`, `{path}`). Whether a server runs or not: the copy is taken through a read-only connection, it is consistent, nothing is migrated and the journal gains nothing. These copies are never pruned: they are yours to remove. Exit 1 on a home that holds no board |
| `wzdr restore <file>` | put a backup in the board's place. **Refused while a server runs** (exit 1: `wzdr stop` first). The board it replaces is first copied to `<home>/backups/wzdr-before-restore-<instant>.db` — a copy made as a backup is, with what a server that was killed left in the write-ahead file —, then `<file>` becomes the database; `<file>` itself is left where it is. Refused, nothing changed, when `<file>` is not a database or is the board's own. A board that cannot be read is replaced all the same, its files kept as they were. The next `wzdr serve` migrates an older backup as any start does, and refuses one written by a newer version ([Upgrading](upgrading.md), « Going back ») |
| `wzdr harness list` | the harnesses and their state |
| `wzdr harness resume <id>` | lift a suspension |
| `wzdr harness login <id>` | the harness's own login, for the agents of the tool |
| `wzdr setup --status` | the six steps of the installation — `sandbox`, `git`, `lead`, `agents`, `roles`, `project` —, one line each: a mark, what it found or what is missing (in your language), and the commands to run; exit 1 when it is not complete. It reads the server and starts none (exit 3 with none running, pointing to `wzdr setup`) |
| `wzdr setup [--yes] [--lead <id>] [--agents <id,…>] [--repo <path>]` | the assistant: a conversation on the terminal that makes the installation complete — the lead's harness, the logins, the roles' harnesses (each role without a usable harness is explained in a phrase and chosen among the usable ones — `keep` leaves it —, the review on another one when there is one, with `review.cross_harness = require`; the first time at least two harnesses are usable and every active role shares the same one — including on a later run once a second harness is connected, even when the installation is otherwise complete — it asks **once** who reviews, proposing the other harness, and remembers the answer including `keep`; an existing choice made via `wzdr role set` or `wzdr setting set review.cross_harness` counts as answered. With `--yes` on an existing installation, or once complete and answered, it changes nothing and prints the lead, the review role, `review.cross_harness`, and the commands to change them), the toolchains of the user's home it proposes to mount read-only (`[[sandbox.mount]]`, as `wzdr doctor` lists them), the project — with it, the command that checks it before a merge, proposed when the repository leaves no doubt (`make check` for a `check` target of its Makefile, else `cargo test` or `npm test` when only one of the two applies); an empty answer takes the proposal, `-` (or `none`) sets none, and so does an empty answer with no proposal; `--yes` asks nothing, sets none and says the command to type (and its git identity: when git has no `user.name`/`user.email` for it, it says the commits would carry a guessed one and asks for both), and, before the server starts, a configured port another server holds (it says so and proposes a free one for this home). It ends on the page's bare address and `wzdr open`, and offers to open it signed in (as `wzdr open` does, through `$BROWSER`, else `xdg-open`/`open` when a desktop is there; never with `--yes`); no token is ever in what it prints. When `WZDR_HOME` is not the default home it says `export WZDR_HOME=…` **once, before its steps**, and the commands it prints after are bare (the hook line for Hermes, which goes in a file of Hermes, keeps its `WZDR_HOME=`). **It is the first command of a new home, so it starts the server it talks to** (as `wzdr serve --detach`, on the port of `config.toml`) when no address is given and none answers; with an address (`--url`, `WZDR_URL`) or without a terminal on its input and without `--yes` it starts none (exit 3). When the sandbox does not run and an active role asks for one, it stops at that step: the cause, the gesture that repairs it (install `bubblewrap`, or the kernel setting that refuses user namespaces; on macOS `sandbox-exec`), no question, exit 1; run again, it takes up there. It proposes no toolchain mount while the sandbox fails. It asks one question at a time on its error output, with the default in brackets; an answer it does not know is asked again three times, then the default is taken. A change of `[lead] harness` is read by a server only at its start, so it offers to start it again, on the port it had — never while a run is active: it then prints `wzdr stop` and `wzdr serve --detach` to run later. `--yes` takes every default (it logs nobody in but the harnesses `--agents` names); `--lead`, `--agents` and `--repo` answer three questions in advance (`--lead` has no effect when the lead is already set and names another harness: the command prints a message saying so and how to change it under `[lead]` in `config.toml`). An input that is a terminal, a pipe or a file is one to ask on; `/dev/null` is none: the state is printed, exit 1. After a login it reads the harnesses again with `?fresh=true` (never the probe kept before it), and the roles step says in the probe's words why a harness is left (`` `claude-code` is not installed (…) ``). Run on a complete installation once the review question is settled, it prints the lead and review summary and asks nothing. **A `config.toml` the server has not read** (an earlier run of the assistant wrote it and was interrupted, or you edited it) is asked of the server (`GET /api/config`), not remembered: the assistant ends, complete installation included, by offering the restart, as above; `--status`, or a run with no input, only says it, as `wzdr doctor` does when a server answers; a file that cannot be read is said and nothing is restarted, and a changed `[server] port` is left to `wzdr stop` then `wzdr serve --detach`, for a restart by the assistant keeps the port it had |
| `wzdr skills [--role <name>]` | what the sessions of the tool are told to read: a line a skill — name, duty, when it is read, bytes, `edited` when the installed text is not the one this version offers, `newer text beside it` when a `SKILL.md.new` waits —, and a last line when a skill passes 8 000 bytes or the skills read at the start of a duty pass 12 000. `--role` prints the lines a run of that role finds under « Skills » in its first message (it asks the server for the role). The list needs no server |

Projects, roles, settings (the user alone changes them):

| Command | |
|---|---|
| `wzdr init [--name <n>] [--verify <cmd>]` | register the repository of the current folder. The project's short name (slug) is made of `--name`, or of the folder's name: lower case, accented Latin letters written plain (`Épicerie d’été` gives `epicerie-d-ete`), `-` between words, `project` when no letter or digit is left; a short name already taken is refused: give another `--name` |
| `wzdr project list` | the projects, with their status and description |
| `wzdr project show <slug>` | one project: status, description, links, and a `repository:` line for each repository more; where there is no check command it says « none: cards are merged with no verification » |
| `wzdr project set <slug> [--name <n>] [--main-branch <b>] [--verify <cmd>] [--description <text>] [--status <s>] [--merge <local\|pull_request>]` | change it; an empty `--verify` clears the check; `--merge` is the user's: `local` merges here, `pull_request` pushes a branch and opens a pull request ([the merge queue](workflow.md)); `--description` (one line) and `--status` `scoping` or `active` are the lead's too, `done` the user's |
| `wzdr project archive <slug>` | set a project apart, when none of its cards is open (the user) |
| `wzdr project unarchive <slug>` | bring an archived project back as it was (the user) |
| `wzdr project link <slug> <to>` | say that a project builds on another (the user or the lead) |
| `wzdr project unlink <slug> <to>` | take that back (the user or the lead) |
| `wzdr project repo add <slug> [--path <path>] [--name <name>] [--main-branch <b>] [--verify <cmd>]` | add a repository to a project (the user): the one of the current folder, or `--path`; the name defaults to the folder's, in lower case with accented Latin letters written plain. The server resolves the path; `wzdr init` in a repository that a project holds is refused, the sentence names the project |
| `wzdr project repo list <slug>` | the repositories more of a project: name, path, branch, check command |
| `wzdr project repo set <slug> <name> [--main-branch <b>] [--verify <cmd>]` | change its branch or check command (the user); an empty `--verify` clears it |
| `wzdr project repo remove <slug> <name>` | remove it (the user), while no card names it; prints those left |
| `wzdr project spec <slug>` | the specification, on the output (`--version <n>` reads version `n` instead of the current one); on the error output its version and how to change it (`--set <file> --base <n>`). Anyone with a token reads it; an agent finds the current one as `spec.md` in its context folder |
| `wzdr project spec <slug> --history` | the versions, newest first: number, author, instant, note — never a text |
| `wzdr project spec <slug> --set <file> --base <n> [-m <note>]` | save the text of a file (`-`: standard input) as a new version, written from version `n` (the user or the lead): exit 1 when `n` is not the current version, the sentence says what to do; a text equal to the current one writes nothing. `--set` without `--base` is a usage error (exit 2) |
| `wzdr project spec <slug> --restore <n>` | save the text of version `n` again, on top of the current version, with the note « restores version n »; it can meet the same refusal |
| `wzdr role list` | the roles |
| `wzdr role show <name>` | one role |
| `wzdr role set <name> [--duty <d>] [--harness <id>] [--model <m>] [--effort <e>] [--prompt <text>] [--skill <s>]… [--max-instances <n>] [--network <host\|none>] [--sandbox <enforced\|off>]` | change what is given; a new role needs `--duty` (`work` or `review`) and `--harness` |
| `wzdr role enable <name>` | let it be launched |
| `wzdr role disable <name>` | launch it no more |
| `wzdr setting list` | all settings |
| `wzdr setting get <key>` | one setting |
| `wzdr setting set <key> <value>` | change it |

What waits for the user, the notepad and the logbook (the lead reads them too):

| Command | |
|---|---|
| `wzdr awaiting` | what waits for the user, as the home page lists it: the open requests, the cards to validate that the lead may not, to review, the gestures, the unread mentions; the cards the lead may validate come last |
| `wzdr note add <text>` | add a note to the notepad (the user and the lead); `-` reads standard input |
| `wzdr note list [--all]` | the open notes, newest first; `--all` adds the closed ones |
| `wzdr note card <id> --project <slug> [--title <text>]` | make a card of the backlog of a note: the title is the note's first line, the description the whole note |
| `wzdr note discard <id>` | discard a note |
| `wzdr logbook [--hours <n>]` | the runs and the marks of the last 12, 24 (default) or 72 hours, as lines, oldest first |

Answering:

| Command | |
|---|---|
| `wzdr request answer <id> --choice <word> [--set <field>=<value>]… [-m <text>]` | answer; `<word>` is an option's id, `none`, or the verdict (`passed`, `failed`, `approved`, `changes`); `--set` reads `true` or `false` for a tick and a number for a number field |

## For the lead (and the user)

Being told:

| Command | |
|---|---|
| `wzdr lead start` | run the lead's session in this terminal: the command asks the server what to launch — the lead's harness, or the installation's assistant while the installation is not complete —, stands in the project's folder, sets the launch's environment (its token is the only one, and nothing of the environment is printed) and replaces itself with the harness; exit 1 when it cannot (the user) |
| `wzdr wait [--timeout <s>]` | the lead: return with what there is to know, and acknowledge it; exit 4 after 1800 s (at most 3600) |
| `wzdr inbox [--ack]` | what has not been told yet; `--ack` (the lead) marks it told. After a digest, `inbox`, `wait` and the stop hook print a line for each answer still to apply (`wzdr request applied`): they are not notices, acknowledging does not silence them |
| `wzdr lead hook stop [--format claude\|agy]` | the lead's stop hook: reads its JSON, prints at most one answer, never fails; the digest it hands over ends with the answers still to apply. `claude` (the default, what every command line written before meant) prints `{"decision":"block","reason":…}` or nothing, and reports the payload's `session_id`; `agy` prints `{"decision":"continue","reason":…}` or `{}`, and reports the payload's `conversationId` |
| `wzdr lead hook turn --format hermes` | the lead's per-turn hook on Hermes: prints `{"context":…}` holding the digest when there is one, nothing otherwise, never fails; it reports the payload's `session_id` when it holds one. The user adds the two lines that make it a hook of each turn to Hermes's own configuration: the tool writes nothing there |

Cards:

| Command | |
|---|---|
| `wzdr card create <title> [-d <text>] [--project <slug>] [--parent <id>] [--assignee <name>] [--reviewer <name>] [--priority <p>] [--status <column>] [--repo <name>]` | a new card; without `--project`, the project of the current folder (its own repository's or one of its repositories more), or the only non-archived one; inside the folder of an archived project it is refused instead of falling back to another ([Projects](workflow.md#projects)). Without `--repo`: the parent's repository when there is a parent, else the repository more that holds the current folder, else the project's own; `--repo ""` is the project's own |
| `wzdr card edit <id> [--title <t>] [-d <text>] [--priority <p>] [--assignee <name>] [--reviewer <name>] [--parent <id>] [--repo <name>]` | change it; `--repo` moves a card that has not run (`""`: the project's own) |
| `wzdr card take <id>` | assign to oneself and put in progress |
| `wzdr card move <id> <column>` | `backlog`, `todo`, `in_progress`, `review`, `done` (validation); an agent's move to `review` is refused while its worktree holds uncommitted files |
| `wzdr card relaunch <id>` | give it another try |
| `wzdr card archive <id>` | take it off the board |
| `wzdr card triage <id> <accept\|dismiss> [-m <text>]` | answer a proposal |

Operations — the pages of the settings, as lines (`--json`: the route's body):

| Command | |
|---|---|
| `wzdr ops harnesses` | each harness: its probe, what its adapter declares, the roles that run on it, its quota windows |
| `wzdr ops incidents` | what is wrong now — what, since when, what lifts it — or « no incident »; then the runs that failed in the last seven days |
| `wzdr ops consumption [--days <n>]` | tokens and cost by harness, role and day over 1, 7 (default) or 30 days; a cost nobody gave is « unknown », a sum that lacks some « at least » |
| `wzdr ops performance [--days <n>]` | the cycle and the waits over 7, 30 (default) or 90 days: count, median, ninth decile, longest |
| `wzdr ops diagnostic` | the server's own checks, in order: `ok`, `warning` or `failing`, with the command that mends it. **Exit 1 when a check is failing** (`wzdr doctor` is the one that needs no server) |
| `wzdr events [--kind <k>] [--card <id>] [--project <slug>] [--actor <a>] [--before <id>] [--limit <n>]` | the time line: the last events of the journal, **the newest last** as a log reads, 100 at most (`--limit`); `--kind` takes a kind (`card.moved`) or a family written with its dot (`run.`); `--before` is the page before an event |

Runs:

| Command | |
|---|---|
| `wzdr run log <id> [--tail <lines>]` | the harness's stream |
| `wzdr run stop <id>` | stop a run |
| `wzdr run message <id> <text>` | write to a running agent; the words are kept as a comment, and the answer says what became of them: « written to the session », « queued: the session has not taken it yet » (a harness told through a file, or a session slow to read its input) or « not delivered: kept as a comment » (also for a run that is over) |

## For an agent (and everybody)

Reading:

| Command | |
|---|---|
| `wzdr board [--project <slug>] [--mine]` | the cards by column; with several projects, a block each — `== <slug> [<status>] <name> (<open cards>)` —, none for an archived project or a `done` one with no open card; `--mine`: those the user holds, assigned to them or for them to review |
| `wzdr card show <id>` | the card, its comments and why it moves or not; with `--json`, the card alone |
| `wzdr card comments <id>` | its comments |
| `wzdr why <id>` | why it moves or not, its instants in local time like the other commands' |
| `wzdr runs [--active]` | the runs, newest first |
| `wzdr run show <id>` | one run |
| `wzdr request list [--open]` | the requests |
| `wzdr request show <id>` | one request as its page reads it: the question, each part of its form that is not empty, the answer, who applied it |

Acting (an agent: on its own card):

| Command | |
|---|---|
| `wzdr card comment <id> <text>` | add a comment |
| `wzdr card review <id> <approve\|changes> [-m <text>]` | a verdict; `changes` needs `-m` |
| `wzdr card freeze <id> -m <reason> [--until-card <id>]… [--until-request <id>]` | hold the card |
| `wzdr card unfreeze <id>` | thaw it |
| `wzdr card propose <title> [-d <text>]` | suggest a card (on the repository more that holds the current folder, when there is one) |
| `wzdr request ask <card> [<text>] --kind <decision\|trial\|validation> [--option <label>]… [--recommend <n>] [--source <file>] [--freeze]` | ask the user. With `--source` (a JSON file, or `-`) the file is the whole request — kind, text and form — and `--kind`, the text, `--option` and `--recommend` are refused (exit 2). Without it the labels become options `o1`, `o2`…, `--recommend` names one by its place from 1 (a decision needs exactly one) and the text is the reason |
| `wzdr request applied <id> [-m <note>]` | say what was done with an answer |
| `wzdr gesture <card> <title> -d <text> [--freeze]` | ask the user for something only a human can do, as a card assigned to them; `-d -` reads standard input; `--freeze` makes the card wait for it |
| `wzdr request withdraw <id>` | take it back |
| `wzdr deliver <card> <file> --element <domain>/<element> [--what <text>]` | hand a file of the card's `work/` folder or worktree over as a [deliverable](deliverables.md) |
