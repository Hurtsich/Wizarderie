# Concepts

Cette page nomme les briques : le lead, les cartes et leurs cinq colonnes. Les règles exactes sont dans la [référence du flux](../../workflow.md).

```figure
concepts-schema
```

## Le lead

Le **lead** est une session interactive unique sur votre propre harnais, hébergée dans le terminal de l’application de bureau. Sans l’application, `wzdr lead start` lance la même session dans un terminal à vous. Il tourne sur la machine, hors bac à sable, avec le jeton `lead`.

- Il cadre le travail, tient les cahiers des charges, crée les cartes, trie les propositions et traite les avis de `wzdr wait` ou du hook de sa session.
- Quand `delegation` est activée, il valide à votre place les cartes approuvées, sauf s’il en est l’auteur ou l’approbateur, ou si la branche a bougé depuis l’approbation ([règles de délégation](../../workflow.md#validation-by-delegation)).
- Le réveil automatique du lead n’a pas encore été vérifié en essai réel sur tous les harnais.

## Une carte et ses cinq colonnes

Une **carte** est un travail : un titre, une description (le plan), un responsable, un relecteur, une priorité (`low`, `medium`, `high`, `urgent`), des commentaires et éventuellement des sous-cartes. Elle appartient à un projet et traverse cinq colonnes :

```figure
concepts-graph
```

| Colonne | Ce qu’elle veut dire |
|---|---|
| **Backlog** (`backlog`) | travail prévu ; le dispatcher n’y lance rien |
| **À faire** (`todo`) | prête : le dispatcher la prend pour son responsable |
| **En cours** (`in_progress`) | en cours dans `.worktrees/card-<id>`, branche `card/<id>` |
| **En relecture** (`review`) | attend un verdict : approuver (`approve`) ou demander des corrections (`changes`) |
| **Fait** (`done`) | validée ; la file de fusion la prend |

Un verdict « Corrections demandées » (`changes`) renvoie la carte « En cours » et compte un tour ; après deux tours, le troisième ne lance rien et une personne regarde. Rouvrir une carte « Fait » efface sa validation, son verdict et la trace de sa fusion.

## Propositions et sous-cartes

Un agent ne crée pas de carte : il en **propose** une (`wzdr card propose`). Elle arrive au « Backlog » et y reste jusqu’à ce que vous ou le lead l’acceptiez ou l’écartiez (`wzdr card triage <id> accept`). Une carte dont une sous-carte n’est ni « Fait » ni archivée ne peut pas être validée.

```figure
proposal-graph
```

## À lire ensuite

- [Rôles et relecture](roles-and-review.md) — qui prend une carte.
- [Les exécutions](runs.md) — ce qui se passe une fois prise.
