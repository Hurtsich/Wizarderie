#!/usr/bin/env bash
# The repository is public: nothing a push would publish may carry a path or a host name of a machine or
# something that looks like a token or a key.
# - Tracked files of the working tree, which also may not point to the plans of the increments: they are not
#   published. Prints each hit as file:line.
# - Every commit of HEAD: authors and committers use a noreply address; names and messages carry no machine,
#   key or private card number. Prints each hit as `commit <sha> <field>`, never the value.
# Exits 1 on a hit.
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

# The commits. An address a commit may show: GitHub's private one, any `noreply@`, or one of a domain
# reserved for examples and tests (RFC 2606; the tool's own merges use one).
public_address='@users\.noreply\.github\.com$|^noreply@[^@]+$|@([A-Za-z0-9-]+\.)*(invalid|example)$|@example\.(com|org|net)$'
# A host of a local network, after an `@` or alone (`settings.local.json` and `.env.local` are files).
end='($|[^A-Za-z0-9._-]|\.($|[^A-Za-z0-9]))'
host="@[A-Za-z0-9.-]+\\.(local|lan|home|localdomain|internal)$end"
host="$host|(^|[^A-Za-z0-9._/-])[A-Za-z0-9][A-Za-z0-9-]*\\.(local|lan|localdomain)$end"
# A card of a private board: four digits after `#`, or any number called a card or a task. A shorter bare
# number is an issue or a pull request of the forge.
card='(^|[^A-Za-z0-9&#/])#[0-9]{4}($|[^A-Za-z0-9])|(card|task|carte|tâche) *#[0-9]+'

if git rev-parse -q --verify HEAD >/dev/null; then
  work=$(mktemp -d) || exit 2
  trap 'rm -rf "${work:?}"' EXIT
  git --no-replace-objects log --no-show-signature --encoding=UTF-8 \
    --format='%x01%h%x1f%ae%x1f%ce%x1f%an%x1f%cn%n%B' HEAD >"$work/log" || exit 2
  # Two files, line for line: where a text comes from, and the text. A commit GitHub made itself (a new
  # repository, a merge on the site) is published already: nothing is left to stop.
  awk -F '\037' -v where="$work/where" -v text="$work/text" '
    function put(field, value) { print sha " " field > where; print value > text }
    BEGIN { printf "" > where; printf "" > text }
    /^\001/ {
      sha = substr($1, 2); number = 0; published = ($3 == "noreply@github.com")
      if (!published) {
        put("author", $2); put("committer", $3); put("author name", $4); put("committer name", $5)
      }
      next
    }
    !published {
      number++
      put("message line " number, $0)
      # Every address the line holds, the ssh form `git@<host>` aside.
      rest = $0
      while (match(rest, /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z][A-Za-z]+/)) {
        address = substr(rest, RSTART, RLENGTH)
        rest = substr(rest, RSTART + RLENGTH)
        if (index(address, "git@") != 1) put("address of message line " number, address)
      }
    }
  ' "$work/log" || exit 2
  # Nor a path under a placeholder (`<root>/home/…`).
  sed -E 's#/home/agent##g; s#(<[A-Za-z0-9_-]+>)/(home|Users)/#\1/#g' "$work/text" >"$work/allowed" || exit 2

  {
    # Addresses: those that are not public.
    grep -anvE "$public_address" "$work/text" | cut -d: -f1 |
      awk 'NR == FNR { bad[$1] = 1; next }
        (FNR in bad) && / (author|committer)$|address of/ { print FNR " " $0 ": not a noreply address" }' - "$work/where"
    # Anywhere: a machine or a key.
    { grep -anE "$home|$prefixed" "$work/allowed"; grep -aniE "$labelled|$host" "$work/allowed"; } | cut -d: -f1 |
      awk 'NR == FNR { bad[$1] = 1; next }
        (FNR in bad) && !/address of/ { print FNR " " $0 ": names a machine or a key" }' - "$work/where"
    grep -aniE "$card" "$work/text" | cut -d: -f1 |
      awk 'NR == FNR { bad[$1] = 1; next }
        (FNR in bad) && / message line / { print FNR " " $0 ": cites a card of a private board" }' - "$work/where"
  } >"$work/found"
  if [[ -s $work/found ]]; then
    sort -n "$work/found" | sed 's/^[0-9]* /commit /'
    echo "commits: rewrite them before any push (CONTRIBUTING.md, « Your git identity »)"
    hits=1
  fi
fi

exit "$hits"
