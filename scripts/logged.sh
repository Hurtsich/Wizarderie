#!/usr/bin/env bash
# Usage: logged.sh <name> <step-name>=<command>...
# Runs the steps in order and stops at the first failure. Everything goes to .tmp/<name>.log; the log
# and this script's stdout end on one line that says the result:
#   <name>: OK <short sha> in <s> s    |    <name>: FAILED at <step>
# A step may name what failed in the file $LOGGED_FAILED points to (the e2e suites do): the line is
# then "<name>: FAILED <what>". Lines of the log starting with "::note " are repeated on stdout.
set -uo pipefail

[[ $# -ge 2 ]] || { echo "usage: logged.sh <name> <step-name>=<command>..." >&2; exit 2; }
name=$1
shift
for step in "$@"; do
  [[ $step == ?*=?* ]] || { echo "logged.sh: not <step-name>=<command>: $step" >&2; exit 2; }
done

mkdir -p .tmp
log=$PWD/.tmp/$name.log
failed=$PWD/.tmp/$name.failed
: >"$log"
rm -f "$failed"
start=$SECONDS

finish() {
  grep '^::note ' "$log" | sed 's/^::note //'
  echo "$1" | tee -a "$log"
  exit "$2"
}

for step in "$@"; do
  label=${step%%=*}
  command=${step#*=}
  echo "::step $label" >>"$log"
  before=$(wc -l <"$log")
  if ! LOGGED_FAILED=$failed bash -c "$command" >>"$log" 2>&1 </dev/null; then
    # The end of the failed step, for whoever only reads this output.
    tail -n +"$((before + 1))" "$log" | tail -n 30
    if [[ -s $failed ]]; then
      finish "$name: FAILED $(tr '\n' ' ' <"$failed" | sed 's/ *$//')" 1
    fi
    finish "$name: FAILED at $label" 1
  fi
done

sha=$(git rev-parse --short HEAD 2>/dev/null) || sha=0000000
finish "$name: OK $sha in $((SECONDS - start)) s" 0
