#!/usr/bin/env bash
# Usage: scripts/upgrade-fixture.sh <commit> <version>
#
# Writes crates/wzdr/tests/fixtures/homes/<version>/: the home the binary of <commit> leaves after a
# fixed script was played on it, as text. The suite of the upgrade starts today's binary on it
# (crates/wzdr/tests/e2e_upgrade.rs; docs/upgrading.md, « What the suite plays »).
#
# It builds <commit> in a throw-away folder, plays the board below with the fake harness, stops the
# server, then writes the database's dump, an export of each repository, config.toml and skills/.
# Not a gate: no gate builds an older commit. A home that is committed is never edited: a new version
# is a new folder. Run again on a version that has its home, it writes the same exports and a dump
# that differs by its instants alone (`git diff --stat`), which is how that is read.
# Needs git, cargo, python3 and a sandbox that runs (`wzdr doctor`).
set -euo pipefail

[[ $# == 2 ]] || { echo "usage: upgrade-fixture.sh <commit> <version>   (version: v0.1.0)" >&2; exit 2; }
commit=$1
version=$2
[[ $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "upgrade-fixture: <version> is written v0.1.0" >&2; exit 2; }

root=$(git rev-parse --show-toplevel)
out=$root/crates/wzdr/tests/fixtures/homes/$version
# Not under /tmp: a run's sandbox mounts a folder of its own there.
mkdir -p "$root/.tmp"
work=$(mktemp -d "$root/.tmp/upgrade-fixture.XXXXXX")
home=$work/home

say() { echo "upgrade-fixture: $*" >&2; }
fail() { say "$*"; exit 1; }

# The command line of that version, with nothing of the caller's environment.
w() {
  env -i PATH=/usr/local/bin:/usr/bin:/bin HOME="$work/user" LANG=C.UTF-8 \
    WZDR_HOME="$home" WZDR_FAKE_HARNESS=1 ${as_token:+WZDR_TOKEN="$as_token"} "$work/bin/wzdr" "$@"
}
# The same, as the lead.
lead() { as_token=$(<"$home/lead.token") w "$@"; }
as_token=

finish() {
  [[ ! -e $home/server.json ]] || w stop >/dev/null 2>&1 || true
  rm -rf "${work:?}"
}
trap finish EXIT

# read_json '<python expression over v>' : reads a JSON document on stdin.
read_json() { python3 -c 'import json, sys; v = json.load(sys.stdin); print(eval(sys.argv[1]))' "$1"; }
card() { w --json card show "$1" | read_json "$2"; }
# Polls a command until it prints `True`, thirty seconds at most.
until_true() {
  local what=$1 tries=0
  shift
  until [[ $("$@" 2>/dev/null) == True ]]; do
    tries=$((tries + 1))
    [[ $tries -lt 300 ]] || fail "waited in vain for $what"
    sleep 0.1
  done
}
# The runs of a card, newest first, as `v`.
runs_of() { w --json runs | read_json "(lambda v: $2)([r for r in v if r['card_id'] == $1])"; }
runs_over() { runs_of "$1" 'len(v) > 0 and all(r["ended_at"] for r in v)'; }
# new_card <title> <fake script, or nothing> <more flags of `card create`…>: prints the card's number.
new_card() {
  local title=$1 script=$2
  shift 2
  if [[ -n $script ]]; then
    w --json card create "$title" -d "$(printf 'fake:\n%b\n' "$script")" "$@" | read_json 'v["id"]'
  else
    w --json card create "$title" "$@" | read_json 'v["id"]'
  fi
}
expect() { [[ $2 == "$3" ]] || fail "$1 is $2, not $3: the script's own numbers no longer hold"; }

# --- the binary of that commit -----------------------------------------------------------------
say "exporting $commit"
mkdir -p "$work/src" "$work/bin" "$work/user"
git -C "$root" archive "$commit" | tar -x -C "$work/src"
# A target folder of its own, whatever the caller's: in a shared one cargo takes the binary of another
# export of this workspace for this one's (same crates, and an export's files are as old as its commit).
say "building it (a cold build, in a target folder of its own)"
(cd "$work/src" && CARGO_TARGET_DIR="$work/target" cargo build --release -p wzdr)
# Under the name the agents call it by: a run's sandbox puts this folder on its PATH.
cp "$work/target/release/wzdr" "$work/bin/wzdr"
# What the binary must say of itself at its first start: the migrations of that commit, no other.
migrations=$(find "$work/src/crates/wzdr-store/migrations" -name '*.sql' | wc -l)
# What that version's command line can do is read in its own help.
has() { w "$@" --help >/dev/null 2>&1; }
# says <word> <command…>: the help of that command holds the word.
says() { w "${@:2}" --help 2>/dev/null | grep -q -e "$1"; }

# --- the repositories ---------------------------------------------------------------------------
# Every commit gets the date of its place in the history, so that two runs of this script write the
# same commits. The agents commit inside a sandbox that is given no variable of the caller: the hook
# is the one place that reaches their commits. It is also the agent's shell (as in scenario S2): the
# commit named « ask for a trial » asks one with the run's own token.
epoch=1767225600
new_repo() {
  local dir=$work/$1
  mkdir -p "$dir"
  git -C "$dir" init -q -b main
  git -C "$dir" config user.name Test
  git -C "$dir" config user.email test@wzdr.invalid
  echo "$1" >"$dir/README.md"
  git -C "$dir" add README.md
  GIT_AUTHOR_DATE="$epoch +0000" GIT_COMMITTER_DATE="$epoch +0000" git -C "$dir" commit -qm start
  sed "s/@EPOCH@/$epoch/" >"$dir/.git/hooks/post-commit" <<'EOF'
#!/bin/sh
[ -z "$FIXTURE_AMENDING" ] || exit 0
export FIXTURE_AMENDING=1
at="$((@EPOCH@ + 60 * $(git rev-list --count HEAD))) +0000"
GIT_COMMITTER_DATE="$at" git commit -q --amend --no-edit --no-verify --date="$at"
[ "$(git log -1 --format=%s)" = "ask for a trial" ] || exit 0
# From the second version a trial has a form: its steps, what to look at, what to fill.
if wzdr request ask --help | grep -q -e --source; then
  wzdr request ask "$WZDR_CARD" --source - --freeze <<'FORM'
{
  "kind": "trial",
  "text": "Does the lid close?",
  "form": {
    "context": "The lid is printed two tenths wider.",
    "steps": ["Print the lid.", "Put it on the box."],
    "criteria": ["It closes without force."],
    "fields": [
      {"id": "seconds", "label": "Seconds to close it", "kind": {"type": "number", "unit": "s"}, "required": false}
    ]
  }
}
FORM
else
  wzdr request ask "$WZDR_CARD" "Does the lid close?" --kind trial --freeze
fi
EOF
  chmod +x "$dir/.git/hooks/post-commit"
}
new_repo repo
new_repo second

# --- the board ----------------------------------------------------------------------------------
cd "$work/repo"
w serve --detach --port 0 >/dev/null
expect "the schema of the binary of $commit" "$(w --json status | read_json 'v["health"]["schema"]')" "$migrations"
cp "$home/config.toml" "$work/config.toml"
w init >/dev/null
(cd "$work/second" && w init >/dev/null)
for role in worker qc; do w role set "$role" --harness fake >/dev/null; done
worked=(--assignee worker --reviewer qc --status todo)

# 1: merged. Its merge is a fast-forward: the main branch is the agent's own commit.
id=$(new_card "merged before the upgrade" 'commit one.txt the first work\nmove review\nreview approve read and run' "${worked[@]}")
expect "the first card" "$id" 1
until_true "the approval of card 1" card 1 'v["review_state"] == "approved"'
until_true "the end of the runs of card 1" runs_over 1
w card move 1 done >/dev/null
until_true "the merge of card 1" card 1 'bool(v["merged_sha"])'
until_true "the end of the merge of card 1" runs_over 1
# No commit of the merge queue's own, whose date nothing here could set.
expect "« card 1 was merged at the commit that was approved »" "$(card 1 'v["merged_sha"] == v["approved_sha"]')" True

# 2: in review, with its verdict, and a comment of the lead that names the user.
id=$(new_card "in review with its verdict" 'commit two.txt the second work\nmove review\nreview approve nothing to say' "${worked[@]}")
expect "the second card" "$id" 2
until_true "the approval of card 2" card 2 'v["review_state"] == "approved"'
until_true "the end of the runs of card 2" runs_over 2
lead card comment 2 "@user two.txt is ready for you" >/dev/null

# 3: in backlog, holding a decision of two labels — one with quotes in it — asked by the lead and
# answered by the user with a label and a line of text.
id=$(new_card "kept in backlog" '')
expect "the third card" "$id" 3
width=(request ask 3 "Which width?" --kind decision --option 'Keep "11" mm' --option 'Go to 12 mm')
if says --recommend request ask; then
  lead "${width[@]}" --recommend 2 >/dev/null
  w request answer 1 --choice o2 -m "but slowly" >/dev/null
else
  lead "${width[@]}" >/dev/null
  w request answer 1 --option 1 -m "but slowly" >/dev/null
fi

# 4: a trial asked by an agent — the hook, in its run — still open, its card frozen on it; from the
# second version it has a form.
id=$(new_card "waits for a trial" 'commit lid.txt ask for a trial' "${worked[@]}")
expect "the fourth card" "$id" 4
until_true "the freeze of card 4" card 4 'v["frozen"]["until_request"] == 2'
until_true "the end of the run of card 4" runs_over 4

# 5: the second project's one card, and a deliverable handed over from its folder.
id=$(new_card "kept in the second" '' --project second)
expect "the fifth card" "$id" 5
mkdir -p "$work/second/.worktrees/card-5"
echo "text" >"$work/second/.worktrees/card-5/guide.md"
(cd "$work/second/.worktrees/card-5" && w deliver 5 guide.md --element docs/guide --what "the guide" >/dev/null)

# 6: a card a run works on when the server is stopped.
id=$(new_card "at work across the upgrade" 'commit work.txt half of the work\nsleep 600000' "${worked[@]}")
expect "the sixth card" "$id" 6
until_true "the session of card 6" runs_of 6 'len(v) == 1 and bool(v[0]["session"]) and not v[0]["ended_at"]'
committed() { [[ $(git -C "$work/repo" rev-list --count main..card/6 2>/dev/null) == 1 ]] && echo True; }
until_true "the commit of card 6" committed

# From the second version: a gesture and a note (the request with a form is the trial of card 4).
if has gesture; then
  id=$(lead --json gesture 3 "Plug the printer in" -d "It is on the shelf; nothing can go wrong." | read_json 'v["id"]')
  expect "the gesture's card" "$id" 7
  w note add "Ask for a wider lid" >/dev/null
fi

# From the third: a specification of two versions, a link, a repository more with a card on it.
if has project spec; then
  echo "What the app is." >"$work/spec.md"
  w project spec repo --set "$work/spec.md" --base 0 >/dev/null
  echo "And what it is not." >>"$work/spec.md"
  w project spec repo --set "$work/spec.md" --base 1 >/dev/null
  w project link second repo >/dev/null
  new_repo service
  w project repo add second --path "$work/service" >/dev/null
  id=$(new_card "on the repository more" '' --project second --repo service)
  expect "the card of the repository more" "$id" 8
fi

# An installed skill edited by the user.
echo "My own note." >>"$home/skills/board/SKILL.md"

w stop >/dev/null
[[ ! -e $home/server.json ]] || fail "the server did not stop"
cmp -s "$home/config.toml" "$work/config.toml" || fail "config.toml changed after the first start"

# --- the home, as text ----------------------------------------------------------------------------
say "writing $out"
rm -rf "${out:?}"
mkdir -p "$out"
repos=(repo second)
[[ ! -d $work/service ]] || repos+=(service)
names=(repo.txt repo2.txt repo3.txt)
for i in "${!repos[@]}"; do
  git -C "$work/${repos[$i]}" fast-export --all >"$out/${names[$i]}"
done
cp "$home/config.toml" "$out/config.toml"
cp -r "$home/skills" "$out/skills"

python3 - "$home/wzdr.db" "$out/db.sql" "${repos[@]/#/$work/}" <<'EOF'
import sqlite3, sys

database, out, *repos = sys.argv[1:]
conn = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
lines = [line for line in conn.iterdump() if not line.startswith('INSERT INTO "tokens"')]
text = "\n".join(lines) + "\n"
# The longest path first: a repository's folder may start with another's.
placeholders = ["{{REPO}}", "{{REPO2}}", "{{REPO3}}"]
for path, placeholder in sorted(zip(repos, placeholders), key=lambda pair: -len(pair[0])):
    assert text.count(f"'{path}'") == 1, f"{path} is not in the database once, as a whole value"
    text = text.replace(f"'{path}'", f"'{placeholder}'")
open(out, "w").write(text)
EOF

# --- what was written is what it says ---------------------------------------------------------------
# No row of `tokens`, no token and no hash of one.
! grep -q 'INSERT INTO "tokens"' "$out/db.sql" || fail "the dump holds a row of tokens"
python3 - "$home" "$out" <<'EOF'
import pathlib, sqlite3, sys

home, out = map(pathlib.Path, sys.argv[1:])
secrets = [(home / name).read_text().strip() for name in ("token", "lead.token")]
conn = sqlite3.connect(f"file:{home / 'wzdr.db'}?mode=ro", uri=True)
secrets += [row[0] for row in conn.execute("SELECT hash FROM tokens")]
assert len(secrets) > 2, "the home holds no token: nothing was checked"
for file in out.rglob("*"):
    if file.is_file():
        text = file.read_text()
        for secret in secrets:
            assert secret not in text, f"{file} holds a token or its hash"
EOF
# No path of this machine: the throw-away folder is the only place the script wrote in.
! grep -rqF -e "$work" -e "$root" "$out" || fail "a file of $out holds a path of this machine"
# The commits the database names are those of the exports.
python3 - "$out" "$work/check" <<'EOF'
import pathlib, re, subprocess, sys

out, check = map(pathlib.Path, sys.argv[1:])
named = set(re.findall(r"(?<![0-9a-f])[0-9a-f]{40}(?![0-9a-f])", (out / "db.sql").read_text()))
assert named, "the database names no commit"
held = set()
for export in sorted(out.glob("repo*.txt")):
    repo = check / export.stem
    subprocess.run(["git", "init", "-q", str(repo)], check=True)
    with export.open("rb") as text:
        subprocess.run(["git", "-C", str(repo), "fast-import", "--quiet"], stdin=text, check=True)
    listed = subprocess.run(["git", "-C", str(repo), "rev-list", "--all"], check=True, capture_output=True)
    held |= set(listed.stdout.decode().split())
missing = named - held
assert not missing, f"the database names commits the exports do not hold: {sorted(missing)}"
print(f"upgrade-fixture: {len(named)} commits named by the database, all in the exports", file=sys.stderr)
EOF
say "$version is written: $(du -sh "$out" | cut -f1), schema $migrations"
