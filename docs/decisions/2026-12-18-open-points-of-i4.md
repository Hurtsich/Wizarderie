# The open points of I4, as the user settled them

The plan of I4, the last increment of the specification, was written on four questions to the user (its §20,
P1 to P4) and on fifteen choices of its own (K1 to K15). The user answered the four on 2026-12-18, before the
first card. This page is the record of those answers and choices as the increment's closing found them: built
as written, or carried by name. **There is no later increment to hand anything to**: what is carried says who
holds it.

| # | Question | Decision | State |
|---|---|---|---|
| P1 | The pull request in place of a local merge: in I4? | **Yes, last and apart** — an experiment on a real forge, then the engine, then the pages. | closed — measured on a forge first (X5), built (C57, C58), scenarios S39 and S40. **The product's own way was never played against a real forge from end to end**: carried, with the first use of it |
| P2 | The list of the hosts an agent may reach: in I4? | **No: a plan of its own, after I4.** | not built; the network of a role stays all or nothing, said in [`../security.md`](../security.md) and in the guide |
| P3 | The application as a bundle to install, signed, with its own update? | **Not in I4: with the first publication.** | not built; the tool is built from its repository, and the guide says how |
| P4 | The cost of the real trials. | **2 USD aimed at, 5 USD at the very most, two points of a five-hour window of Claude Code, no session of `agy`.** | closed — the real upgrade was played on Hermes and on Claude Code, for a few cents |

## The plan's own choices

None was changed by the plan's two reviews.

| # | Choice | State |
|---|---|---|
| K1 | An operations page is computed when it is read; nothing is stored for it but a quota's last reading | built (C49, C51); scenario S32 reads the database for what is not there |
| K2 | A quota is read where its harness gives it, and a harness that gives none has none | built (C50); scenario S34 |
| K3 | A cost is the harness's figure or « unknown »; a session's total is read as a difference | built (C50); scenario S31. A cost recorded by an earlier version is not corrected |
| K4 | The documentation is bundled in the page: a guide in English and in French, the reference in English | built (C47, C56); scenario S37 |
| K5 | An upgrade is tested from homes real binaries wrote; a version is a number | built (C44); scenario S30. This version is `0.4.0` |
| K6 | A run ended because its card was frozen is a stop of the class the server's stop is | built (C48); scenario S31 |
| K7 | A run that handed over and stays is ended a success after five minutes | built (C48); scenario S38 |
| K8 | The pull request is a project's mode, built last, and the configuration's second version comes with it | built (C57, C58); scenarios S39 and S40 |
| K9 | `delivered` means « written to the session »; « queued » is a third word | built (C51); scenario S31 |
| K10 | The settings' pages never change `config.toml`; the lead reads and does not save | built (C52, C53); scenario S36 |
| K11 | Incidents have a page and a mark on the tab; the home page stays what waits for the user's answer | built (C54); scenario S32 |
| K12 | Performance is read from the cards, the runs and the requests, not from the journal | built (C49, C55); scenario S38 |
| K13 | The backup and the restore come with the homes | built (C44); scenario S41 |
| K14 | The poll of a status command is a constant, twice an hour while a harness is in use | built (C50); scenario S34 |
| K15 | Hermes's probe trusts a file the login writes, not Hermes's own configuration read back | built (C45); scenario S31. A setting undone by hand is not seen: said in [`../harnesses/hermes.md`](../harnesses/hermes.md) |

## What the closing itself settled

- **The grace of a hand-over has a switch for the tests.** A scenario that waits the real five minutes would
  have made every run of the suite pay for it. `WZDR_FAKE_HANDOVER_GRACE_MS` is read beside the harness of the
  tests (`WZDR_FAKE_HARNESS=1`) and is ignored on a user's server; a test holds the length in service, and the
  real wait was measured once by hand. The alternative was a setting: nobody asked to change that length, and a
  setting more is a cost of its own.
- **A test never repeats the version.** Raising it to `0.4.0` broke one scenario that had `0.1.0` written out:
  it reads the crate's own now, as `openapi.json` is generated from it.

- **What the loaded board and the real upgrade showed was mended, not listed.** Six small defects, each with a test
  that fails without its mend: the page of incidents that asked git four times for every card waiting for its merge,
  a worktree added while another is pruned, instants read as seconds on the page of harnesses, a cost under a cent
  shown as nothing, a warning on every new board about its own database, a capability called by another's name. The
  largest was a figure nothing read any more (`branch_ahead`): it is gone, and a merge alone says what a branch
  holds, as it already did.

## Why these answers

- **P1** keeps a promise of the specification without making everybody pay for it: a project that merges
  locally — every project until its owner says otherwise — runs the code it ran before.
- **P2** shares the sandbox and the three adapters with nothing else of the increment, and `host` or `none`
  already is « the network follows the role's rule ».
- **P3** waits for something to be published: a bundle nobody can fetch serves nobody, signing needs
  certificates, and an update needs a published release.
- **P4** bounds what a headless trial may spend before it is run, as in the three increments before.
