#!/usr/bin/env bash
# The repository is public: no tracked file may carry a home path of a machine or something that looks
# like a token or a key. Prints each hit as file:line and exits 1. Reads the working tree.
set -uo pipefail

cd "$(git rev-parse --show-toplevel)" || exit 2

home='(^|[^A-Za-z0-9._-])/(home|Users)/[A-Za-z0-9._-]+'
prefixed='(^|[^A-Za-z0-9_-])(sk-[A-Za-z0-9_-]{8,}|ghp_[A-Za-z0-9]{8,})'
labelled='(token|key|secret)[^0-9a-f]{1,20}[0-9a-f]{40,}'

# Not an installation's: the sandbox's own home, and the sample path of the plan of I1 (its test of
# this script), allowed in the plan's folder only.
allow() {
  local line=${1//\/home\/agent/}
  [[ $2 == docs/plans/* ]] && line=${line//\/home\/somebody\/x/}
  printf '%s\n' "$line"
}

hits=0
while IFS= read -r -d '' file; do
  [[ -f $file && ! -L $file ]] || continue
  while IFS=: read -r number line; do
    rest=$(allow "$line" "$file")
    if grep -qE "$home" <<<"$rest" || grep -qE "$prefixed" <<<"$rest" || grep -qiE "$labelled" <<<"$rest"; then
      echo "$file:$number"
      hits=1
    fi
  done < <(grep -InE -i "$home|$prefixed|$labelled" -- "$file")
done < <(git ls-files -z)

exit "$hits"
