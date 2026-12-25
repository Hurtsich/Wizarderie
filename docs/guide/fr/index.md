# Guide wzdr

Ce guide présente wzdr, un tableau local où un lead interactif coordonne des agents sans écran, chacun dans son worktree git et son bac à sable. Chaque page porte un schéma (comment c’est organisé) et un graphe (ce qui se passe, dans quel ordre) et suffit à elle seule pour se servir de l’outil ; les pages de référence, en anglais, donnent les règles exactes.

```figure
index-schema
```

## Ce qu’est wzdr

wzdr est un seul programme (`wzdr`) : il fait tourner un serveur local sur `127.0.0.1` et fournit la ligne de commande par laquelle tout le monde agit. Une application de bureau montre le tableau et héberge le terminal du lead.

| Élément | Rôle |
|---|---|
| **Vous (`user`)** | Le seul humain : vous décidez, répondez et validez. |
| **Le lead** | Une session interactive sur votre propre harnais (`claude-code`, `hermes` ou `agy`). Il cadre le travail, écrit les cartes, répond aux avis et valide par délégation les cartes approuvées. |
| **Les agents sans écran** | Des exécutions d’arrière-plan lancées par le dispatcher quand une carte entre dans « À faire » ou « En relecture ». Chaque exécution travaille dans son worktree git et son bac à sable. |
| **Le tableau** | Cinq colonnes : Backlog (`backlog`), À faire (`todo`), En cours (`in_progress`), En relecture (`review`) et Fait (`done`), une file de fusion qui fait avancer votre branche principale, et un accueil qui montre ce qui vous attend. |

Un **harnais** est le programme qui fait tourner un modèle : Claude Code, Hermes ou Antigravity (`agy`).

```figure
index-graph
```

## Ce qu’il n’est pas

- **Pas un service en ligne.** Aucun compte wzdr, aucune télémétrie, aucune machine distante. Le serveur n’écoute que sur `127.0.0.1` et garde son état en SQLite sous `<home>` (`WZDR_HOME`, par défaut `~/.local/share/wzdr`).
- **Pas une simple boucle de prompts.** Chaque changement d’état passe par une transaction, est inscrit au journal et vérifié par les [règles du flux](../../workflow.md).
- **Pas un serveur à plusieurs.** Un seul humain (`user`) possède le tableau et ses jetons.
- **Pas vérifié sur macOS.** Il a été construit et essayé sur Linux (`bubblewrap`) ; macOS reste expérimental ([liste de contrôle](../../macos.md)).

## Lire dans cet ordre

- [Premiers pas](first-steps.md) — installer, puis mener une première carte jusqu’à votre branche principale.
- [Concepts](concepts.md) — le lead, les cartes, les colonnes.
- [Rôles et relecture](roles-and-review.md) — qui travaille, qui relit, qui valide.
- [Les exécutions](runs.md) — ce que fait un agent, pourquoi une carte attend, comment une exécution se termine.
- [Quand il a besoin de vous](asking-you.md) — demandes, gestes, mentions, accueil.
- [Worktrees et fusion](worktrees-and-merge.md) — comment le travail arrive sur votre branche.
- [Les projets](projects.md) — plusieurs applications, cahiers des charges, livrables.
- [Les écrans](screens.md) — chaque écran de l’application.
- [Les commandes](commands.md) — chaque commande.
- [Paramètres et opérations](settings-and-operations.md) — les pages de réglages et de santé.
- [Configuration](configuration.md) — clés de réglage, `config.toml`, variables, dossier `<home>`.
- [Harnais](harnesses.md) — Claude Code, Hermes et `agy` côte à côte.
- [Sécurité](security.md) — ce que voit un agent et ce qui reste ouvert.
- [Étendre wzdr](extending.md) — rôles, compétences, adaptateurs.
- [Mise à niveau](upgrading.md) — nouvelles versions, sauvegardes, retour en arrière.
