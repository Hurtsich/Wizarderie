---
name: asking
description: How to ask the user for a choice, a trial, a look or a gesture, so that the board wakes them and your card waits.
read: when you need the user: a choice, a trial, a look, or something only a human can do
duty: any
---

# Asking the user

A question in a comment wakes nobody. Four ways of asking do: each one is a request (or a card) the user sees on the home page.

## 1. Which one

- A choice among named things → a **decision**.
- « Run this and tell me what you see » → a **trial**.
- « Look at this and accept it or not » → a **validation**.
- What only a human can do (an install, a login, a device, a push) → a **gesture**.

A question the card's description or the code answers is not asked: read first.

## 2. The source

Write the whole request in one file and ask with it; `--freeze` holds your card until the answer.
`--source` holds the whole request (text and kind included): do not add the text, `--kind`, `--option`
or `--recommend` to it, the command refuses them.

```text
wzdr request ask <card> --source <file> --freeze
```

Without a file, a short request is asked with flags only. A decision takes 2 to 5 `--option` and exactly one
`--recommend`; a validation takes neither (a trial needs its steps, so a `--source` file):

```text
wzdr request ask <card> "<the question>" --kind decision --option <label> --option <label>... --recommend <n> --freeze
wzdr request ask <card> "<the question>" --kind validation --freeze
```

A decision, two options, one recommended, and why:

```json
{
  "kind": "decision",
  "text": "Which width for the tile's glyph?",
  "form": {
    "context": "The glyph is cut at 11 mm today and prints hard to read.",
    "options": [
      {"id": "keep", "label": "Keep 11 mm", "implies": "nothing changes",
       "pros": ["no reprint"], "cons": ["still hard to read"], "recommended": false},
      {"id": "wider", "label": "Go to 12 mm", "implies": "the tiles are printed again",
       "pros": ["reads at arm's length"], "cons": ["three hours of printing"], "recommended": true}
    ],
    "why": "The reprint is cheap and the complaint came twice."
  }
}
```

A trial, three steps, one criterion, and a number to fill:

```json
{
  "kind": "trial",
  "text": "Does the export open in your viewer?",
  "form": {
    "context": "The export now writes the file in the new format.",
    "steps": [
      "Run `make export` in the project folder.",
      "Open `out/model.glb` in your viewer.",
      "Rotate the model once around."
    ],
    "criteria": ["The model is whole, with no hole in its surface."],
    "fields": [
      {"id": "seconds", "label": "Seconds to open", "kind": {"type": "number", "unit": "s"}, "required": false}
    ]
  }
}
```

A validation with nothing to fill (the question and the two verdicts are the page):

```json
{
  "kind": "validation",
  "text": "Is the new palette fine?",
  "form": {}
}
```

A gesture is not a request but a card for the user, with no source file:

```text
wzdr gesture <card> "<what to do>" -d - --freeze
```

If the board refuses the form, it lists **every** problem at once: fix them all, then ask again.

## 3. What makes a good one

- One question a request. Two questions are two requests.
- The recommended option, and why, in the form's `why`.
- What each option implies, in the user's terms, not yours.
- Steps the user can run as written: the exact command, the file to open.
- For a gesture: why it is needed, the exact commands, what can go wrong, how to undo.

## 4. After the answer

You are launched again and told the answer in words. Act on it, then say what you did with it:

```text
wzdr request applied <id> -m "<what you did with it>"
```

Until then the answer shows as « to apply » on the home page and in the lead's digest.

## 5. Mentions

Write `@lead` in a comment when the lead must look. Write `@user` only for something to read: a question is a request, never a mention.

End your turn once the frozen request or gesture is posted; the board launches you again.
