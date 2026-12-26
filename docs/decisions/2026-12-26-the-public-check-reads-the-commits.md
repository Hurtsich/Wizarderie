# The public check reads the commits too

Date: 2026-12-26.

## Context

A push publishes the commits, not only the files: their authors, committers and messages. `public-check.sh` read
the working tree alone, so a commit made under a machine's address passed `make check`.

## Decision

- **Every commit of `HEAD` is read**, pushed or not: the check says the same thing on every clone.
- **Generic patterns only.** The script is public: it holds no name, no number and no path of an installation.
- **Addresses are allowed, not listed as bad**: a noreply address (GitHub's, or `noreply@…`) or a reserved domain
  (`.invalid`, `example`), which the tool's own merges use. No name is imposed. The same holds for every address a
  message holds, `git@<host>` aside.
- **A commit whose committer is `noreply@github.com` is skipped.** GitHub made it, so it is published: nothing is
  left to stop. The first commit of the repository is one, with a personal author address.
- **A card number is `#` and four digits, or « card #… », « task #… »**, in messages only: a shorter bare number
  is an issue or a pull request of the forge, and files hold colours.

## Consequences

- A contributor with a public address has to set a noreply one (`CONTRIBUTING.md`, « Your git identity »).
- A bare name in a message (a person, a private project, a machine with no domain) is not caught: no generic
  pattern names it. It takes a reading, or a list kept outside the repository, before a push.
- An issue or a pull request numbered 1000 or more is cited without `#`, or the rule changes.
- The committer of a commit is what its maker says: the exception stops mistakes, not a forger.
