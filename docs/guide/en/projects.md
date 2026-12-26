# Projects

A **project** is an application with its repository: its cards form one lane of the board.

```figure
projects-schema
```

## Register one

From a repository, or from the **Projects** page:

```sh
wzdr init --name demo --verify "make test"
wzdr project list
wzdr project show demo
```

Its **short name** (`demo` here), which the commands take and which names its folder, is made of the name once, at registration: accents are written plain (`Épicerie d’été` gives `epicerie-d-ete`), and renaming the project does not change it. Two projects cannot share one: give the second another name.

A project has a status (`scoping`, `active`, `done` — only you set `done`), a description, a main branch and a check command. It can be archived once none of its cards is open (`wzdr project archive demo`, then `unarchive`), and it can say that it builds on another (`wzdr project link`).

## More than one repository

A project whose services live apart can hold several. Each card targets one.

```sh
wzdr project repo add demo --path ../demo-api --name api
wzdr project repo list demo
```

## The specification

Each project has a versioned Markdown specification. Saving names the version you started from, so two people cannot overwrite each other; agents find the current one as `spec.md`.

In the browser, a draft that was changed and not saved is asked about before it is lost: when you follow a link, go back or forward, reload or close the tab.

```sh
wzdr project spec demo
wzdr project spec demo --set spec.md --base 1 -m "add the export"
wzdr project spec demo --history
```

```figure
projects-graph
```

## Deliverables

What a card makes for somebody to use goes in `<home>/projects/<slug>/deliverables/<domain>/<element>/`; drafts stay in the card's `work/` folder. A new file of the same name moves the old one to `versions/`. The **Deliverables** page opens, downloads and copies the path of each.

```sh
wzdr deliver 1 guide.md --element docs/guide --what "The user guide"
```

```figure
deliver-graph
```

## Read next

- [Screens](screens.md) — the project's page.
- [Deliverables reference](../../deliverables.md) — the layout and rules.
