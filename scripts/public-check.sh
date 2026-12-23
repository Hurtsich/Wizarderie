#!/usr/bin/env bash
# The repository is public: no tracked file may carry a home path of a machine or something that looks
# like a token or a key, nor point to the plans of the increments, which are not published. Prints each hit
# as file:line and exits 1. Reads the working tree.
set -uo pipefail

cd "$(git rev-parse --show-toplevel)" || exit 2

home='(^|[^A-Za-z0-9._-])/(home|Users)/[A-Za-z0-9._-]+'
prefixed='(^|[^A-Za-z0-9_-])(sk-[A-Za-z0-9_-]{8,}|ghp_[A-Za-z0-9]{8,})'
labelled='(token|key|secret)[^0-9a-f]{1,20}[0-9a-f]{40,}'
# A path into the plans' folder, or a link to it from a page of docs/: a plan is cited by its name (« plan of I4,
# §10.4 »), docs/decisions/2026-12-22-the-plans-are-not-published.md.
plans='docs/(plans)/|\]\(([^)]*/)?(plans)/'

# Not an installation's: the sandbox's own home.
allow() { printf '%s\n' "${1//\/home\/agent/}"; }

hits=0
while IFS= read -r -d '' file; do
  [[ -f $file && ! -L $file ]] || continue
  while IFS=: read -r number line; do
    rest=$(allow "$line")
    if grep -qE "$home" <<<"$rest" || grep -qE "$prefixed" <<<"$rest" || grep -qiE "$labelled" <<<"$rest"; then
      echo "$file:$number"
      hits=1
    fi
  done < <(grep -InE -i "$home|$prefixed|$labelled" -- "$file")
  [[ $file =~ ^docs/(plans)/ ]] && continue
  while IFS=: read -r number _; do
    echo "$file:$number: points to the plans, which are not published: cite the plan by its name"
    hits=1
  done < <(grep -InE "$plans" -- "$file")
done < <(git ls-files -z)

exit "$hits"
