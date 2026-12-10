#!/usr/bin/env bash
# The tests of the gates themselves (tests 1 to 4 of card C0); `make check` runs them.
set -uo pipefail

repo=$(cd "$(dirname "$0")/../.." && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "${scratch:?}"' EXIT

fail() {
  echo "gates: $current: $1" >&2
  exit 1
}

# A throw-away repository with one commit, so that no test touches this one.
new_repo() {
  local dir=$scratch/$1
  mkdir -p "$dir"
  git -C "$dir" init -q
  git -C "$dir" -c user.name=test -c user.email=test@wzdr.invalid commit -q --allow-empty -m start
  echo "$dir"
}

t01_a_failing_step_stops_the_gate() {
  cd "$(new_repo t01)" || fail "no repository"
  "$repo/scripts/logged.sh" demo a=true b=false 'c=touch ran-c' >out 2>&1
  [[ $? == 1 ]] || fail "exit status is not 1"
  [[ $(tail -n 1 .tmp/demo.log) == "demo: FAILED at b" ]] || fail "last line of the log: $(tail -n 1 .tmp/demo.log)"
  [[ $(tail -n 1 out) == "demo: FAILED at b" ]] || fail "last line of stdout: $(tail -n 1 out)"
  [[ ! -e ran-c ]] || fail "step c ran"
}

t02_a_green_gate_says_the_commit_and_the_time() {
  cd "$(new_repo t02)" || fail "no repository"
  local out
  out=$("$repo/scripts/logged.sh" demo a=true) || fail "exit status is not 0"
  [[ $(tail -n 1 <<<"$out") =~ ^demo:\ OK\ [0-9a-f]+\ in\ [0-9]+\ s$ ]] || fail "stdout: $out"
  [[ $(tail -n 1 .tmp/demo.log) == "$(tail -n 1 <<<"$out")" ]] || fail "the log ends on another line"
}

families() {
  local expected=$1 got
  shift
  got=$(printf '%s\n' "$@" | make -s --no-print-directory -C "$repo" e2e-families)
  [[ $got == "$expected" ]] || fail "$* gave « $got », not « $expected »"
}

t03_the_diff_names_its_e2e_suites() {
  families none docs/x.md
  families none docs/x.md skills/board/SKILL.md README.md
  families none docs/plans/i1/plancheck.py
  families none skills/board/data.json
  families core crates/wzdr-core/src/lib.rs docs/x.md
  families core scripts/logged.sh
  families core Makefile
  families ui app/src/App.tsx
  families all docs/x.md crates/wzdr-core/src/lib.rs app/src/App.tsx
  families all Cargo.lock
}

t04_a_home_path_is_refused() {
  cd "$(new_repo t04)" || fail "no repository"
  # Written in two pieces: this file is tracked and must pass the check itself.
  local home="/ho""me" users="/Us""ers" sk="s""k-"
  echo "nothing to see, /home/agent and /home/<name>/ and a task-force-of-many" >clean.txt
  git add clean.txt
  "$repo/scripts/public-check.sh" >out || fail "a clean tree is refused: $(cat out)"

  local sample
  for sample in "$home/somebody/x" "$users/somebody/x" "key: ${sk}0123456789abcdef" \
    "token = $(printf 'a1%.0s' {1..20})"; do
    printf 'first\n%s\n' "$sample" >dirty.txt
    git add dirty.txt
    "$repo/scripts/public-check.sh" >out && fail "accepted: $sample"
    [[ $(cat out) == "dirty.txt:2" ]] || fail "hit printed as: $(cat out)"
  done
}

for current in t01_a_failing_step_stops_the_gate t02_a_green_gate_says_the_commit_and_the_time \
  t03_the_diff_names_its_e2e_suites t04_a_home_path_is_refused; do
  ("$current") || exit 1
  echo "gates: $current ok"
done
