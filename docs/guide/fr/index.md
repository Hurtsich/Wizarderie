# Guide wzdr

Ce guide présente wzdr, un tableau local où un lead interactif coordonne des agents autonomes dans des worktrees git et des bacs à sable. Il explique comment les pièces s’assemblent et renvoie vers les pages de référence pour les règles et commandes exactes.

## Ce qu’est wzdr

wzdr est un binaire unique (`wzdr`) qui lance un serveur local sur `127.0.0.1` et fournit la ligne de commande par laquelle tout le monde agit. Une application de bureau affiche le tableau et héberge le terminal du lead.

| Élément | Rôle |
|---|---|
| **Le lead** | Une session interactive sur votre propre harnais (`claude-code`, `hermes` ou `agy`). Il cadre le travail, rédige des cartes, traite les avis et valide les cartes approuvées par délégation. |
| **Les agents autonomes** | Des exécutions en arrière-plan lancées par le dispatcher lorsqu’une carte entre dans `À faire` ou `En relecture`. Chaque exécution travaille dans son propre worktree git et son bac à sable. |
| **Le tableau** | Cinq colonnes (`Backlog`, `À faire`, `En cours`, `En relecture`, `Fait`), une file de fusion qui avance `main` en avance rapide, et une page **Accueil** qui n’affiche que ce qui vous attend. |

Tout tourne en local : le serveur écoute uniquement sur `127.0.0.1`, enregistre l’état dans SQLite sous `<home>` (`WZDR_HOME`, par défaut `~/.local/share/wzdr`) et n’envoie rien à l’extérieur sauf si vous donnez accès au réseau à un agent ou configurez une forge.

## Ce qu’il n’est pas

- **Pas un service en ligne.** Aucun compte wzdr, aucune télémétrie, aucun serveur distant.
- **Pas une simple boucle de prompts.** Chaque changement d’état passe par une transaction unique, est consigné dans le journal et vérifié selon les [règles du workflow](../../workflow.md).
- **Pas un serveur multi-utilisateurs.** Une seule personne (`user`) possède le tableau et ses jetons.
- **Pas vérifié sur macOS.** L’outil a été conçu et testé sous Linux (`bubblewrap`) ; le bac à sable macOS est expérimental ([liste de contrôle macOS](../../macos.md)).

## Pour aller plus loin

- [Premiers pas](first-steps.md) — d’un binaire compilé à une première carte fusionnée.
- [Concepts](concepts.md) — le lead, les colonnes, les rôles, la relecture croisée, le gel, les demandes, les gestes, les worktrees et les projets.
- [Paramètres et opérations](settings-and-operations.md) — configuration, incidents, consommation, diagnostic, performance et journal.
- [Harnais](harnesses.md) — Claude Code, Hermes et `agy` côte à côte.
- [Sécurité](security.md) — ce qu’un agent voit dans son bac à sable et ce qui reste ouvert.
- [Étendre wzdr](extending.md) — ajouter des rôles, des compétences ou des adaptateurs.
- [Mise à niveau](upgrading.md) — changer de binaire, sauvegarder et restaurer.
