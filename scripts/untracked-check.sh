#!/usr/bin/env bash
# What a fresh clone would not have: a file that git ignores, or does not track yet, where the code, the
# tests and the docs live. The other steps of `check` read the disk and stay green with it. Prints each one
# and exits 1.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)" || exit 2

# `glob`: a bare wildcard would not list the files under a folder it matches.
roots=(app/src app/public ':(glob)crates/*/src/**' ':(glob)crates/*/tests/**' docs scripts)

# Without `--exclude-standard`, `--others` lists the ignored files as well as the untracked ones.
files=$(git -c core.quotePath=false ls-files --others -- "${roots[@]}" ':(exclude,glob)**/__pycache__/**')

[[ -z $files ]] && exit 0
while IFS= read -r file; do
  echo "$file: not in git (ignored or untracked): a fresh clone would not have it"
done <<<"$files"
exit 1
