# Commands

Every act of the application is also a command: `wzdr [--json] [--url <u>] <command>`. `--json` prints the API's document; `--help` on any command lists its flags; `WZDR_LANG=fr` puts the command line in French. Exit codes: 0 done, 1 refused, 2 usage, 3 no server, 4 timed out. Flags and rules are in the [command reference](../../cli.md).

```figure
commands-schema
```

```figure
commands-graph
```

## The server and the machine

| Command | What it does |
|---|---|
| `wzdr serve` | run the server (`--detach` in the background) |
| `wzdr stop` | stop it; runs end first |
| `wzdr status` | health and dispatcher |
| `wzdr doctor` | check the sandbox, git, the harnesses |
| `wzdr setup` | the installation assistant |
| `wzdr open` | open the page, signed in |
| `wzdr token` | print your token, for a script |
| `wzdr backup` | copy the board into `<home>/backups/` |
| `wzdr restore` | put a backup back (server stopped) |
| `wzdr skills` | what sessions are told to read |

## Harnesses

| Command | What it does |
|---|---|
| `wzdr harness list` | their state |
| `wzdr harness login` | log one in for the agents |
| `wzdr harness resume` | lift a suspension |

## Projects

| Command | What it does |
|---|---|
| `wzdr init` | register the current repository |
| `wzdr project list` | list them |
| `wzdr project show` | show one |
| `wzdr project set` | change name, branch, check, merge way, status |
| `wzdr project archive` | set one apart |
| `wzdr project unarchive` | bring it back |
| `wzdr project link` | say it builds on another |
| `wzdr project unlink` | take that back |
| `wzdr project repo add` | add a repository |
| `wzdr project repo list` | list the other repositories |
| `wzdr project repo set` | change its branch or check |
| `wzdr project repo remove` | remove one |
| `wzdr project spec` | read, save or restore the specification |

## Cards

| Command | What it does |
|---|---|
| `wzdr board` | the cards by column (`--mine`: yours) |
| `wzdr card create` | create a card |
| `wzdr card show` | show one |
| `wzdr card edit` | change it |
| `wzdr card take` | assign it to yourself |
| `wzdr card move` | move it; `done` validates |
| `wzdr card comment` | add a comment |
| `wzdr card comments` | read the comments |
| `wzdr card review` | give a verdict |
| `wzdr card freeze` | hold it |
| `wzdr card unfreeze` | thaw it |
| `wzdr card relaunch` | give it another try |
| `wzdr card archive` | take it off the board |
| `wzdr card propose` | suggest a card (agents) |
| `wzdr card triage` | accept or dismiss a proposal |
| `wzdr why` | why a card moves or not |
| `wzdr deliver` | hand over a finished file |

## Runs

| Command | What it does |
|---|---|
| `wzdr runs` | list them (`--active`) |
| `wzdr run show` | show one |
| `wzdr run log` | read the harness's stream |
| `wzdr run stop` | stop it |
| `wzdr run message` | write to the agent |

## Asking and answering

| Command | What it does |
|---|---|
| `wzdr request ask` | ask you a question |
| `wzdr request list` | list the requests |
| `wzdr request show` | read one |
| `wzdr request answer` | answer (you only) |
| `wzdr request applied` | say what was done with it |
| `wzdr request withdraw` | take it back |
| `wzdr gesture` | ask for a human act |
| `wzdr awaiting` | what waits for you |
| `wzdr note add` | write a note |
| `wzdr note list` | list notes |
| `wzdr note card` | turn a note into a card |
| `wzdr note discard` | discard it |
| `wzdr logbook` | the last 12, 24 or 72 hours |

## Roles and settings

| Command | What it does |
|---|---|
| `wzdr role list` | the roles |
| `wzdr role show` | one role |
| `wzdr role set` | create or change one |
| `wzdr role enable` | let it be launched |
| `wzdr role disable` | launch it no more |
| `wzdr setting list` | all settings |
| `wzdr setting get` | one setting |
| `wzdr setting set` | change one |

## Operations

| Command | What it does |
|---|---|
| `wzdr ops harnesses` | state and quotas of the harnesses |
| `wzdr ops incidents` | what is wrong now |
| `wzdr ops consumption` | tokens and cost |
| `wzdr ops performance` | cycle and waits |
| `wzdr ops diagnostic` | the server's own checks |
| `wzdr events` | the journal |

## The lead

| Command | What it does |
|---|---|
| `wzdr lead start` | run the lead's session here |
| `wzdr wait` | wait for news |
| `wzdr inbox` | what was not told yet |
| `wzdr lead hook stop` | the lead's end-of-turn hook |
| `wzdr lead hook turn` | the lead's per-turn hook (Hermes) |

## Read next

- [Screens](screens.md) — the same from the application.
- [Configuration](configuration.md) — the settings these commands change.
