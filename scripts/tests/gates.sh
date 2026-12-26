#!/usr/bin/env bash
# The tests of the gates themselves (tests 1 to 4 of card C0, and the desktop
# shell's step of `check`); `make check` runs them.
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
  families none docs/guide/en/a-picture.svg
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

t09_a_page_that_points_to_the_plans_is_refused() {
  cd "$(new_repo t08)" || fail "no repository"
  # Written in two pieces, as in t04.
  local plans="pla""ns" sample
  mkdir -p "docs/$plans"
  echo "see docs/$plans/I4.md" >"docs/$plans/I4.md"
  echo "the plan of I4, §10.4; decisions/2026-12-22-the-$plans-are-not-published.md" >clean.md
  git add clean.md "docs/$plans/I4.md"
  "$repo/scripts/public-check.sh" >out || fail "a citation by name, or a plan, is refused: $(cat out)"

  for sample in "measured in \`docs/$plans/i4/measures.md\`" "[its plan]($plans/I4.md)" "[the plan](../$plans/I4.md)"; do
    printf 'first\n%s\n' "$sample" >dirty.md
    git add dirty.md
    "$repo/scripts/public-check.sh" >out && fail "accepted: $sample"
    [[ $(cat out) == "dirty.md:2: "* && $(wc -l <out) == 1 ]] || fail "hit printed as: $(cat out)"
  done
}

t11_a_file_git_does_not_have_is_refused() {
  cd "$(new_repo t11)" || fail "no repository"
  printf 'deliverables/\n__pycache__/\n' >.gitignore
  git add .gitignore
  mkdir -p app/src/__pycache__ elsewhere scripts
  echo x >app/src/__pycache__/a.pyc
  echo x >elsewhere/notes
  echo x >scripts/staged.sh
  git add scripts/staged.sh
  "$repo/scripts/untracked-check.sh" >out || fail "a clean tree is refused: $(cat out)"

  local file
  for file in app/src/components/deliverables/ignored.tsx app/public/deliverables/logo.svg \
    crates/x/src/deep/deliverables/mod.rs crates/x/tests/untracked.rs docs/untracked.md "scripts/été.sh"; do
    mkdir -p "$(dirname "$file")"
    echo x >"$file"
    "$repo/scripts/untracked-check.sh" >out && fail "accepted: $file"
    [[ $(cat out) == "$file: "* && $(wc -l <out) == 1 ]] || fail "for $file, printed: $(cat out)"
    rm "$file"
  done
}

# A commit on top of HEAD: author address, committer address, message, then author and committer names.
commit_as() {
  GIT_AUTHOR_NAME=${4:-test} GIT_AUTHOR_EMAIL=$1 GIT_COMMITTER_NAME=${5:-test} GIT_COMMITTER_EMAIL=$2 \
    git commit -q --allow-empty --no-verify -m "$3"
}

t12_a_commit_that_would_leak_is_refused() {
  cd "$(new_repo t12)" || fail "no repository"
  # Written in pieces, as in t04: this file, and the address check, read nothing of an installation here.
  local at="@" home="/ho""me" sk="s""k-" hash="#"
  local ok="1+somebody${at}users.noreply.github.com" own="somebody${at}somewhere.org"
  local box="someone${at}somebox.lo""cal" sha
  "$repo/scripts/public-check.sh" >out || fail "the first commit is refused: $(cat out)"

  # What a history may hold.
  commit_as "$ok" "noreply${at}anthropic.com" "Read settings.local.json and .env.local, see ${hash}12 of the forge

Card 5 waits, /home/agent and <root>${home}/runs are no machine's, colour ${hash}000000.

Cloned from git${at}github.com:somebody/repo.git, as somebody${at}example.org would.
Co-Authored-By: A Model <noreply${at}anthropic.com>"
  "$repo/scripts/public-check.sh" >out || fail "a public commit is refused: $(cat out)"
  # What GitHub committed itself is published already.
  commit_as "$own" "noreply${at}github.com" "Initial commit"
  "$repo/scripts/public-check.sh" >out || fail "a commit of the forge is refused: $(cat out)"
  git branch -q base

  # refused <field> <what commit_as gets>…
  refused() {
    local field=$1
    shift
    git reset -q --hard base
    commit_as "$@"
    sha=$(git rev-parse --short HEAD)
    "$repo/scripts/public-check.sh" >out && fail "accepted: $*"
    [[ $(head -n 1 out) == "commit $sha $field: "* && $(wc -l <out) == 2 ]] || fail "for $*, printed: $(cat out)"
  }
  refused author "$own" "$ok" "Do it"
  grep -qF "$own" out && fail "the address is printed"
  refused committer "$ok" "$own" "Do it"
  refused "author name" "$ok" "$ok" "Do it" "${box}"
  refused "committer name" "$ok" "$ok" "Do it" test "${home}/somebody"
  local sample
  for sample in "Built in ${home}/somebody/x" "Sent by noreply${at}somebox.lo""cal" "Runs on somebox.lo""cal." "Runs on somebox.la""n" \
    "Ask noreply${at}somebox.ho""me" \
    "key ${sk}0123456789abcdef" "token = $(printf 'a1%.0s' {1..20})" "As asked in ${hash}1234" \
    "Follow card ${hash}7" "Task ${hash}12 again" \
    "cmd >${home}/somebody/out"; do
    refused "message line 3" "$ok" "$ok" $'Do it\n\n'"$sample"
  done
  for sample in "Co-Authored-By: Some Body <$own>" "Reported by $own, yesterday" "git${at}github.com:a/b then $own"; do
    refused "address of message line 3" "$ok" "$ok" $'Do it\n\n'"$sample"
  done
  # A bad commit stays found under later good ones.
  commit_as "$ok" "$ok" "Go on"
  "$repo/scripts/public-check.sh" >out && fail "a commit below HEAD is not read"
  grep -q "^commit $sha " out || fail "printed: $(cat out)"
}

# A folder of stubs to put first in PATH: `pkg-config` answers $1, `cargo` writes its arguments to the
# file `cargo.args` beside it and answers $2.
stubs() {
  local dir=$scratch/$current
  mkdir -p "$dir"
  printf '#!/bin/sh\nexit %s\n' "$1" >"$dir/pkg-config"
  printf '#!/bin/sh\necho "$*" >>"%s/cargo.args"\nexit %s\n' "$dir" "$2" >"$dir/cargo"
  chmod +x "$dir/pkg-config" "$dir/cargo"
  echo "$dir"
}

app_target() {
  PATH=$1:$PATH make -s --no-print-directory -C "$repo" "$2" 2>&1
}

t05_without_the_libraries_the_shell_is_skipped_aloud() {
  [[ $(uname -s) == Linux ]] || return 0
  local dir out
  dir=$(stubs 1 1)
  out=$(app_target "$dir" check-app-if-possible) || fail "exit status is not 0: $out"
  [[ $out == "::note check app: desktop shell NOT checked, missing system library: webkit2gtk-4.1"* ]] ||
    fail "stdout: $out"
  [[ ! -e $dir/cargo.args ]] || fail "cargo ran"
  # With no pkg-config at all, that is what is named.
  mkdir "$dir/only" && ln -s "$(command -v uname)" "$dir/only/uname"
  out=$(PATH=$dir/only "$(command -v make)" -s --no-print-directory -C "$repo" check-app-if-possible 2>&1) ||
    fail "without pkg-config, exit status is not 0: $out"
  [[ $out == *"missing system library: pkg-config "* ]] || fail "without pkg-config: $out"
}

t06_with_the_libraries_a_broken_shell_is_red() {
  local dir
  dir=$(stubs 0 1)
  app_target "$dir" check-app-if-possible >/dev/null && fail "a failing cargo is accepted"
  [[ $(head -n 1 "$dir/cargo.args") == "clippy -p wzdr-app "* ]] || fail "cargo got: $(cat "$dir/cargo.args")"
  printf '#!/bin/sh\necho "$*" >>"%s/cargo.args"\n' "$dir" >"$dir/cargo"
  : >"$dir/cargo.args"
  app_target "$dir" check-app-if-possible >/dev/null || fail "a passing cargo is refused"
  [[ $(tail -n 1 "$dir/cargo.args") == "test -p wzdr-app" ]] || fail "cargo got: $(cat "$dir/cargo.args")"
}

t07_check_app_asked_for_by_name_never_skips() {
  [[ $(uname -s) == Linux ]] || return 0
  local dir out
  dir=$(stubs 1 0)
  out=$(app_target "$dir" check-app) && fail "exit status is 0: $out"
  [[ $out == *"check-app: FAILED: missing system library: webkit2gtk-4.1"* ]] || fail "stdout: $out"
}

# `check` itself is run against a `logged.sh` that only lists the steps it is given.
t08_check_plays_the_shell() {
  local dir=$scratch/$current out
  mkdir -p "$dir/scripts"
  printf '#!/bin/sh\nfor step in "$@"; do echo "$step"; done\n' >"$dir/scripts/logged.sh"
  chmod +x "$dir/scripts/logged.sh"
  out=$(make -s --no-print-directory -C "$dir" -f "$repo/Makefile" check 2>&1) || fail "$out"
  grep -qE '^app=.* check-app-if-possible$' <<<"$out" || fail "no app step in: $out"
}

# The application is built with the page inside, after the page; without the libraries nothing is built.
t10_app_installs_both_programs_with_the_page_inside() {
  [[ $(uname -s) == Linux ]] || return 0
  local dir out
  dir=$(stubs 1 0)
  out=$(PATH=$dir:$PATH make -s --no-print-directory -C "$repo" -o deps app 2>&1) && fail "exit status is 0: $out"
  [[ $out == *"app: FAILED: missing system library: webkit2gtk-4.1"* ]] || fail "stdout: $out"
  [[ ! -e $dir/cargo.args ]] || fail "cargo ran: $(cat "$dir/cargo.args")"

  printf '#!/bin/sh\nexit 0\n' >"$dir/pkg-config"
  printf '#!/bin/sh\necho "npm $*" >>"%s/cargo.args"\n' "$dir" >"$dir/npm"
  chmod +x "$dir/npm"
  out=$(PATH=$dir:$PATH make -s --no-print-directory -C "$repo" -o deps app 2>&1) || fail "$out"
  diff <(printf '%s\n' "npm run build" "install --path crates/wzdr --locked" \
    "install --path app/src-tauri --locked --features tauri/custom-protocol") "$dir/cargo.args" ||
    fail "what ran differs"
}

for current in t01_a_failing_step_stops_the_gate t02_a_green_gate_says_the_commit_and_the_time \
  t03_the_diff_names_its_e2e_suites t04_a_home_path_is_refused \
  t05_without_the_libraries_the_shell_is_skipped_aloud t06_with_the_libraries_a_broken_shell_is_red \
  t07_check_app_asked_for_by_name_never_skips t08_check_plays_the_shell \
  t09_a_page_that_points_to_the_plans_is_refused t10_app_installs_both_programs_with_the_page_inside \
  t11_a_file_git_does_not_have_is_refused t12_a_commit_that_would_leak_is_refused; do
  ("$current") || exit 1
  echo "gates: $current ok"
done
