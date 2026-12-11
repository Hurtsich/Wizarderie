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

`WZDR_LANG=fr` asks the server to write its refusals in French (`Accept-Language`, `docs/api.md`); the command
line's own sentences (no server, usage) and its output stay English, and so does everything an agent reads, since
agents set nothing.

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
| `wzdr doctor` | the sandbox and its self-test, git, each harness, the toolchains to mount (on macOS it says the support is experimental); exit 1 when the sandbox does not run |
| `wzdr token` | print the user's token, for the page in a plain browser |
| `wzdr harness list` | the harnesses and their state |
| `wzdr harness resume <id>` | lift a suspension |
| `wzdr harness login <id>` | the harness's own login, for the agents of the tool |

Projects, roles, settings (the user alone changes them):

| Command | |
|---|---|
| `wzdr init [--name <n>] [--verify <cmd>]` | register the repository of the current folder |
| `wzdr project list` | the projects |
| `wzdr project show <slug>` | one project |
| `wzdr project set <slug> [--name <n>] [--main-branch <b>] [--verify <cmd>]` | change it; an empty `--verify` clears the check |
| `wzdr role list` | the roles |
| `wzdr role show <name>` | one role |
| `wzdr role set <name> [--duty <d>] [--harness <id>] [--model <m>] [--effort <e>] [--prompt <text>] [--skill <s>]… [--max-instances <n>] [--network <host\|none>] [--sandbox <enforced\|off>]` | change what is given; a new role needs `--duty` (`work` or `review`) and `--harness` |
| `wzdr role enable <name>` | let it be launched |
| `wzdr role disable <name>` | launch it no more |
| `wzdr setting list` | all settings |
| `wzdr setting get <key>` | one setting |
| `wzdr setting set <key> <value>` | change it |

Answering:

| Command | |
|---|---|
| `wzdr request answer <id> [--option <n>]… [-m <text>]` | answer; `<n>` is the place of an option, counted from 0 |

## For the lead (and the user)

Being told:

| Command | |
|---|---|
| `wzdr wait [--timeout <s>]` | the lead: return with what there is to know, and acknowledge it; exit 4 after 1800 s (at most 3600) |
| `wzdr inbox [--ack]` | what has not been told yet; `--ack` (the lead) marks it told |
| `wzdr lead hook stop` | the lead's stop hook: reads its JSON, prints at most one `{"decision":"block",…}`, never fails |

Cards:

| Command | |
|---|---|
| `wzdr card create <title> [-d <text>] [--project <slug>] [--parent <id>] [--assignee <name>] [--reviewer <name>] [--priority <p>] [--status <column>]` | a new card; without `--project`, the project of the current folder, or the only one |
| `wzdr card edit <id> [--title <t>] [-d <text>] [--priority <p>] [--assignee <name>] [--reviewer <name>] [--parent <id>]` | change it |
| `wzdr card take <id>` | assign to oneself and put in progress |
| `wzdr card move <id> <column>` | `backlog`, `todo`, `in_progress`, `review`, `done` (validation) |
| `wzdr card relaunch <id>` | give it another try |
| `wzdr card archive <id>` | take it off the board |
| `wzdr card triage <id> <accept\|dismiss> [-m <text>]` | answer a proposal |

Runs:

| Command | |
|---|---|
| `wzdr run log <id> [--tail <lines>]` | the harness's stream |
| `wzdr run stop <id>` | stop a run |
| `wzdr run message <id> <text>` | write to a running agent; kept as a comment |

## For an agent (and everybody)

Reading:

| Command | |
|---|---|
| `wzdr board [--project <slug>]` | the cards by column |
| `wzdr card show <id>` | the card, its comments and why it moves or not; with `--json`, the card alone |
| `wzdr card comments <id>` | its comments |
| `wzdr why <id>` | why it moves or not |
| `wzdr runs [--active]` | the runs, newest first |
| `wzdr run show <id>` | one run |
| `wzdr request list [--open]` | the requests |

Acting (an agent: on its own card):

| Command | |
|---|---|
| `wzdr card comment <id> <text>` | add a comment |
| `wzdr card review <id> <approve\|changes> [-m <text>]` | a verdict; `changes` needs `-m` |
| `wzdr card freeze <id> -m <reason> [--until-card <id>]… [--until-request <id>]` | hold the card |
| `wzdr card unfreeze <id>` | thaw it |
| `wzdr card propose <title> [-d <text>]` | suggest a card |
| `wzdr request ask <card> <text> --kind <decision\|trial\|validation> [--option <label>]… [--freeze]` | ask the user; `--kind` has no default and a `decision` has 2 to 5 `--option` |
| `wzdr request withdraw <id>` | take it back |
| `wzdr deliver <card> <file> --element <domain>/<element> [--what <text>]` | hand a file of the card's `work/` folder or worktree over as a [deliverable](deliverables.md) |
