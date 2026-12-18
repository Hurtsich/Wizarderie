# The open points of I3, as the user settled them

The plan of I3 was first written on three questions to the user (`docs/plans/I3.md`, §20, P1 to P3). The
user answered all three on 2026-12-17, before the first card; the plan was revised on the answers, and its
revision reviewed again. This page is the record of those answers and of the plan's own choices (K1 to
K18), as the increment's closing found them: built as written, or carried by name
(`docs/plans/i3/acceptance.md`, « The plan's §20, point by point »).

| # | Question | Decision | State |
|---|---|---|---|
| P1 | What is a project? The plan recommended a lane of the board, several projects sharing one repository. | **The other way round.** « The goal is one repository a project. The tool is for developers, so each project is an app. At a pinch a project may hold several repositories — micro-services. » A project is an app with a repository of its own; **never two projects on one repository**; a project may hold repositories more. | closed — C29 (a repository is one project's, whatever the path's spelling), C42 and C43 (repositories more, a card names its own); scenarios S20 and S21 |
| P2 | What wakes the lead on Hermes and on `agy`: the session's own background watch, or the application feeding the harness in place of a terminal? | **The session's own watch** (`wzdr wait`, kept running by the session), on the three harnesses; a hook or a plug-in is the net. | built — C31, C32, C33; **the trial by a person is not made**: carried as « lead-watch-interactive », now on three harnesses |
| P3 | The cost of the real trials of I3, and the two logins. | **3 USD in all where a provider bills by the token, and at most a twentieth of a five-hour window of `agy`.** The user makes the two logins (gestures G3 and G4); the trials run on a home of their own. | closed — the amounts are in `docs/plans/i3/hermes.md`, `docs/plans/i3/agy.md` and `docs/plans/i3/acceptance.md` |

## The plan's own choices

Each was read by the plan's two reviews. None was changed by them; K6 was confirmed by the user (P2), and
K16 to K18 — made on the margin of P1 — were the lead's to confirm: the lead cut the two cards they shape
(C42, C43) with the rest of the increment, and both are merged.

| # | Choice | State |
|---|---|---|
| K1 | A project is an app: a repository of its own, one spelling | built (C29) |
| K2 | A card never changes project, and is one repository's once it has run | built (C29, C42) |
| K3 | A status and a link act on nothing | built (C29) |
| K4 | The user and the lead write a specification; an agent reads it | built (C31); scenarios S22 and S27 |
| K5 | Each harness runs in the sandbox on a folder of the tool's own, and no socket of the host enters it | built (C30, C32, C33); run for real at the closing |
| K6 | What wakes a lead is its own watch; a hook or a plug-in is the net | built; confirmed by the user (P2); the trial by a person is carried |
| K7 | A capability that an experiment could not see is not declared | built: both adapters declare a message and a resume, each seen by its experiment (X2, X3) and again at the closing |
| K8 | A pull request in place of a merge leaves I3 for I4 | carried to I4 |
| K9 | No mention of a role or an agent | not planned |
| K10 | The assistant is a command on a terminal | built (C34, C39) |
| K11 | The state of an installation is computed, never stored | built (C31); scenario S26 |
| K12 | The two experiments stay cards of wave 0 | done (X2, X3) |
| K13 | The network's list of hosts is measured in I3 and built after | measured (X4, `docs/plans/i3/network.md`); its cards are carried |
| K14 | The application's terminal gives its command the application's own environment, the launch's variables over it | built (C31); the trial at a desktop is carried with the lead's |
| K15 | The assistant starts the server when it is the first command of a home; a reading never does | built (C34); scenario S26 |
| K16 | One merge at a time a project, also when it has several repositories | built (C42); scenario S21 |
| K17 | Several repositories are an added layer, built last | built (C42, C43) |
| K18 | An agent sees the repository of its card, and no other of its project | built (C42); scenarios S21 and S27 |

## Why these answers

- **P1** departs from the plan's recommendation, and removed more than it added: several projects on one
  repository needed the projects' table made again, a lock of the merge queue by repository and a card
  that changes project. One repository a project is what the kernel already held by its table; what the
  answer adds — several repositories for one app — is a layer beside it, which a project of one repository
  never pays for.
- **P2** keeps the lead what the first increment made it: the user's own session of a harness, in a
  terminal. An application that fed the harness in place of that terminal would be another product. Its
  price is said in the plan: a lead that forgets its watch is told at its next turn only — and whether an
  idle session of Hermes or of `agy` wakes at all is a fact only a person at the application can make.
- **P3** bounds what a headless trial may spend before it is run, as P7 did for the first increment.
