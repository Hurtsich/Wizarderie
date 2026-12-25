# Worktrees et fusion

Chaque carte travaille dans sa propre copie de votre dépôt, et seule la file de fusion change votre branche principale.

```figure
merge-schema
```

## Un worktree par carte

Un **worktree** est un second dossier du même dépôt sur une autre branche : `.worktrees/card-<id>` sur `card/<id>`. Un agent ne peut pas passer sa carte « En relecture » (`review`) tant que ce dossier a des fichiers non commités : le refus les liste.

## Lire avant de valider

La fiche de la carte a une section **Changements**, au-dessus de ses boutons : les commits de `card/<id>` et les fichiers avec leurs lignes ajoutées et retirées ; un clic déplie un fichier. Avant la fusion, la branche est comparée à la branche principale ; après, la section garde ce que la fusion a apporté.

## La file de fusion

Quand une carte passe « Fait » (`done`), la file traite une fusion à la fois par projet :

```figure
merge-graph
```

Un conflit, des fichiers non commités ou une vérification en échec renvoient la carte « En cours » (`in_progress`) avec le détail ; votre branche principale ne bouge pas. Sans commande de vérification, les cartes sont fusionnées sans contrôle. Un fichier écrit dans le worktree pendant la vérification garde le worktree et la branche, avec un commentaire qui le dit.

```sh
wzdr project set demo --verify "make test"
```

## Une pull request à la place

Un projet peut proposer ses cartes à sa forge : **Fusions : par une pull request** dans l’en-tête du projet, ou `wzdr project set <slug> --merge pull_request` (à vous de le choisir). Une carte validée est poussée sur `origin` et sa pull request est ouverte avec votre connexion `gh` (2.45.0 ou plus). Elle atterrit quand la pull request est fusionnée sur la forge ; fermée sans fusion, elle revient à son auteur.

```figure
pr-graph
```

Avant de basculer : le titre et la description partent sur la forge, où `#12` et `@nom` lient et notifient ; les branches y restent sauf si la forge les supprime ; un squash est signé par le compte de la forge ; la vérification a tourné à l’ouverture, pas sur ce que la forge fusionnera plus tard. Chaque étape est dans [la référence du flux](../../workflow.md#a-merge-by-pull-request).

## À lire ensuite

- [Les projets](projects.md) — la commande de vérification et la branche.
- [Sécurité](security.md) — ce que voit la vérification.
