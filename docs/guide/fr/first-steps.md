# Premiers pas

Cette page mène d’une machine sans wzdr à une première carte fusionnée sur votre branche principale.

```figure
install-schema
```

## Ce qu’il faut

| Il faut | Pour |
|---|---|
| Rust, par `rustup` | compiler `wzdr` (la version épinglée par le dépôt est récupérée au premier usage) |
| Node 24 ou plus, avec npm | construire la page |
| `git` | les worktrees et les fusions |
| `bubblewrap` (`bwrap`), Linux | le bac à sable des agents |
| au moins un harnais en ligne de commande, avec un compte ou une clé | les agents : `claude-code`, `hermes` ou `agy` ([versions](harnesses.md)) |

## Installer

Clonez le dépôt, puis compilez depuis le clone :

```sh
git clone https://github.com/Hurtsich/Wizarderie.git
cd Wizarderie
make build
cargo install --path crates/wzdr --locked
```

La première construit la page puis le programme ; la seconde met `wzdr` dans votre `PATH` (`~/.cargo/bin`).

## Préparer avec `wzdr setup`

Lancez l’assistant dans un dépôt git à vous, celui où les agents travailleront. Il lui faut au moins un commit, car la branche d’une carte part de votre branche principale.

```sh
wzdr setup
```

Il démarre le serveur local s’il n’en tourne aucun, puis passe six étapes :

1. **Bac à sable** — `bwrap` fonctionne.
2. **Git** — `git` est là.
3. **Lead** — votre harnais interactif, inscrit comme `[lead] harness` dans `config.toml`.
4. **Agents** — `wzdr harness login <id>`, une connexion propre aux agents, à part de la vôtre.
5. **Rôles** — quel harnais chaque rôle utilise ; avec deux harnais, il propose que l’un relise l’autre.
6. **Projet** — enregistre votre dépôt et demande un nom et un courriel de commit si git n’en a pas.

```figure
setup-graph
```

Si le bac à sable ne marche pas, l’assistant s’arrête à la première étape, dit pourquoi et ce qui le répare ; relancez-le après. Il propose un port libre quand l’habituel est pris, et de monter en lecture seule les outils de votre dossier personnel (`~/.cargo/bin`…) que le bac à sable cacherait. Si vous avez donné à l’outil son propre dossier, lancez d’abord l’`export WZDR_HOME=…` qu’il affiche.

Pour regarder sans rien changer :

```sh
wzdr setup --status
```

Sans questions, `--yes` prend les valeurs par défaut ; il ne connecte que les harnais nommés par `--agents`.

## Ouvrir l’application

```sh
wzdr open
```

La page s’ouvre dans votre navigateur, connectée ; aucun jeton n’est jamais dans l’adresse. L’application de bureau, qui ajoute le terminal du lead, se construit depuis le clone avec `make app`, puis se lance par `wzdr-app` (sur Linux il lui faut les bibliothèques système de Tauri, listées dans le CONTRIBUTING du dépôt).

Les captures de ce guide montrent un projet de démonstration : vos cartes seront différentes.

![La page Accueil : ce qui vous attend](../../html/images/fr/home.webp)

## Votre première carte

Depuis le dossier de votre dépôt :

```sh
wzdr card create "Say hello" \
  -d "Add hello.txt with a greeting." \
  --assignee worker --status todo
wzdr board
wzdr why 1
```

```figure
install-graph
```

Le dispatcher prend la carte, la passe « En cours » (`in_progress`), crée `.worktrees/card-1` sur la branche `card/1` et lance une exécution `worker` dans le bac à sable. L’agent commite et remet la carte « En relecture » (`review`), où un rôle de relecture la lit. `wzdr run log 1` montre ce qu’une exécution a dit.

## Valider

![La fiche d’une carte : raison, changements, validation, exécutions](../../html/images/fr/card.webp)

Quand le relecteur approuve, la carte reste « En relecture », marquée « Approuvée ». Lisez les changements dans la fiche de la carte, puis validez là ou avec :

```sh
wzdr card move 1 done
```

La file de fusion rebase `card/1` sur votre branche principale, lance votre commande de vérification si vous en avez mis une (`wzdr project set <slug> --verify "make test"`), fait avancer la branche et nettoie. `hello.txt` est maintenant dans votre dépôt.

```sh
wzdr board
wzdr stop
```

## À lire ensuite

- [Concepts](concepts.md) — ce que vous venez de voir, nommé.
- [Quand il a besoin de vous](asking-you.md) — que faire quand un agent demande.
- [Les commandes](commands.md) — chaque commande.
