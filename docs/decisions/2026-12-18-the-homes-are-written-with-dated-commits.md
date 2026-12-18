# The script of the homes dates its commits, builds apart, and lets an agent ask its trial

**Context.** `scripts/upgrade-fixture.sh` writes the home an earlier version leaves, with that version's
binary (plan of I4, §12.2). Run twice, it must write the same exports: a reviewer reads that a home is the
script's output by running it again. Three things stood in the way, each met while writing it.

**Choice.**
- **Every commit of the script gets the date of its place in the history**, by a `post-commit` hook of the
  throw-away repositories that amends it. A run's sandbox is given no variable of the caller, so the hook
  is the one place that reaches an agent's commit. The merge queue's own commits cannot be dated: the
  script's one merge is a fast-forward, and the script checks it. Two runs then write the same commits, the
  same exports, and dumps that differ by their instants alone.
- **The binary is built in a target folder of its own**, whatever `CARGO_TARGET_DIR` says: built in one
  shared folder, the exports of three commits gave one binary three times (the same bytes, the two later
  builds « finished » in a fraction of a second). An export's files are as old as their commit, older
  than what the first build left, and the crates are the same: touching the files of the second export
  made cargo build it. The script also checks that the schema the binary reports at its first start is
  the number of migration files of the commit.
- **The trial « asked by an agent » is asked by the hook, in the run, with the run's token** — the device
  scenario S2 uses for an agent's shell: the fake agent can only ask a validation. From the second
  version a trial without steps is refused, so that trial carries a form: it is « the request with a
  form » of those homes. The decision is asked by the lead.

**Why not `[sandbox.env]` for the dates.** `config.toml` would no longer be the file that binary wrote,
which is what the suite reads it for.

**Why not write the dates into the exports afterwards.** The commits' ids would change, and the database
names them.
