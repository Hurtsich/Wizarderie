# The open points of I1, as the user settled them

The plan of I1 left nine questions to the user (its §20, P1 to P9) and one choice of its
own to confirm (K13). The user answered all of them on 2026-12-11, at the closing of the increment. What
is not finished by I1 itself is carried, under a name, to the plan of I2 (its §14).

| # | Question | Decision | State |
|---|---|---|---|
| P1 | The interface's language | **English and French from the first version**: two catalogues, one line to switch. The code, its identifiers and its documentation stay English. | the page speaks both, by a card of its own (`2026-12-11-interface-languages.md`); the sentences written by the server and the command line are carried as « french-sentences » |
| P2 | The names of the deliverables model | **English**: `wzdr deliver`, `deliverables/<domain>/<element>/`, `work/<id>-<slug>/`, `README.md`, `versions/<date>/`. No French alias. | closed — it is what C16 built |
| P3 | How the agents' harness is logged in | **A login dedicated to the tool by default** (`wzdr harness login claude-code`), a long-lived token (`token_file`) as the documented alternative. | closed — `docs/harnesses/claude-code.md` |
| P4 | Tauri's system libraries on the build machine | Installed by the user (gesture G1). | closed |
| P5 | macOS | **Shipped « experimental, not verified ».** `docs/macos.md` is the checklist; it will be run on a Mac the user can borrow, and its result closes the point. | carried as « macos-checklist » |
| P6 | The network of agents | **`host` is accepted for I1**, and said plainly in `docs/security.md`: an agent with the network reaches the internet and every service of the host's loopback. An allow-list through a proxy is a card after I1. | carried as « network-allow-list » |
| P7 | The cost of real runs | 2 USD at most for the real run of C17, 5 USD at most for every real trial of that week-end. | closed — the real run cost 0.014 USD |
| P8 | Publishing | **Pushed once the version is stabilised**, and only after three things (below). | carried as « publishing » |
| P9 | A merge on a machine with no sandbox | **Such a machine merges nothing in I1.** A setting `merge.sandbox = off`, the user's alone, may come later. | carried as « merge-without-sandbox » |
| K13 | A delivery replaces the file of the same name only | Confirmed: « one current version » is read per file, not per element. | closed — `docs/deliverables.md` |

## P8: what comes before the first push

Nothing of this repository had been pushed when this was written. Before the first push, in this order:

1. **The git identities of the commits are rewritten.** The commits of I1 were made by the agents that built
   it, on one machine: their author and committer lines carry that machine's address and those agents'
   names. Neither belongs in a public history.
2. **`scripts/public-check.sh` passes, and reads the commits' metadata too.** When this was written it read the
   tracked files of the working tree only; it reads the commits since
   [`2026-12-26-the-public-check-reads-the-commits.md`](2026-12-26-the-public-check-reads-the-commits.md).
3. **The plans are taken out**: the plan, its measures, its briefs and the acceptance page were written on a
   private installation, with paths shortened by hand. The first answer was that a human reads them before the
   push; on 2026-12-22 the user chose not to publish them at all
   ([`2026-12-22-the-plans-are-not-published.md`](2026-12-22-the-plans-are-not-published.md)).

## Why these answers

- **P1** departs from the plan's recommendation (French in I2): the user wants both languages usable from
  the first version. It cost one card, cheap because C14 had already put every string of the page behind a
  catalogue. What that card left in English is what the server and the command line write.
- **P5 and P9 go together.** Until a Mac has run the checklist, a Mac has no verified sandbox, and by P9 a
  machine with no sandbox merges nothing. The first result of the checklist decides whether
  `merge.sandbox = off` is needed at all.
- **P6** is the one place where the sandbox is weaker than it reads; accepting it is only honest with the
  sentence in `docs/security.md` that says so in the user's words.
