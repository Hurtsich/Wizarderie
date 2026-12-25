# When it needs you

An agent that needs a human does not guess: it asks, and the question waits on the **Home** page.

```figure
asking-schema
```

## Requests

A **request** is a question with a form: a `decision` (2 to 5 options, one recommended), a `trial` (steps to follow) or a `validation` (something to look at). Only you answer it. With a freeze, the card waits and starts again at your answer.

```sh
wzdr request ask 1 "Which greeting?" --kind decision \
  --option "Hello" --option "Hi" --recommend 1 --freeze
wzdr request list --open
wzdr request answer 1 --choice o1
wzdr request applied 1 -m "done"
```

For `none`, `failed` or `changes`, add your words with `-m`. Afterwards the answer is « to apply » until someone says what was done with it.

```figure
asking-graph
```

## Gestures

A **gesture** is something only a human can do: install a package, log in, plug a device. It is a card given to `user` in `todo`. Move it to `done` when you have done it: there is nothing to merge, and the card frozen on it starts again.

```sh
wzdr gesture 1 "Install the library" -d "sudo apt install libfoo-dev" --freeze
wzdr board --mine
```

```figure
gesture-graph
```

## Mentions and notes

A comment may name `@user` or `@lead`; nothing else is a mention. A mention of you waits on Home until you open the card. A **note** is a line for yourself and the lead; it can become a card of the backlog.

```sh
wzdr card comment 1 "@user the logo is ready to look at"
wzdr note add "Think about a dark logo"
```

## The home page

It lists what waits for you: requests, cards to validate and to review, gestures, cards to relaunch and unread mentions — the number beside **Home** counts them. Cards the lead may validate are listed apart while a lead session is present. It also shows answers given, your notes, the runs in progress and the **logbook** of the last 12, 24 or 72 hours.

```sh
wzdr awaiting
wzdr logbook --hours 72
```

## Read next

- [Screens](screens.md) — the pages where you answer.
- [Runs](runs.md) — the freeze.
