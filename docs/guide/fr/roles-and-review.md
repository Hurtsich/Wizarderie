# Rôles et relecture

Une carte est travaillée par un rôle, lue par un autre, puis validée par vous (ou par le lead).

```figure
roles-schema
```

## Rôles et instances

Un **rôle** a un devoir (`work` ou `review`), un harnais, éventuellement un modèle et un effort, un prompt, des compétences, un plafond `max_instances`, un mode réseau (`host` ou `none`) et un réglage de bac à sable (`enforced` ou `off`). Trois sont fournis :

| Rôle | Devoir | Instances à la fois |
|---|---|---|
| `worker` | travail | 2 |
| `researcher` | travail | 1 |
| `qc` | relecture | 2 |

Chaque exécution prend le plus petit numéro d’instance libre de son rôle (`worker-1`). Une carte peut aussi être confiée à `user` ou `lead` ; le dispatcher ne lance alors personne.

## Qui relit

Une carte sans relecteur nommé reçoit le premier rôle de relecture actif que `review.cross_harness` autorise. Le **harnais de l’auteur** est celui de la dernière exécution de travail de la carte.

| Valeur | Effet |
|---|---|
| `off` | n’importe quel rôle de relecture |
| `prefer` (défaut) | un autre harnais est choisi quand il y en a un de disponible |
| `require` | la relecture par le harnais de l’auteur est refusée |

Le verdict est « Approuver » (`approve`) ou « Corrections demandées » (`changes`, qui exige un commentaire) :

```sh
wzdr card review 1 changes -m "The greeting is misspelled."
```

```figure
roles-graph
```

## Qui valide

Une approbation ne termine pas la carte : elle reste « En relecture » (`review`), marquée « Approuvée », jusqu’à ce que quelqu’un la passe « Fait » (`done`). C’est vous, ou le lead quand `delegation` est activée, que la carte a été approuvée par un autre que lui, qu’elle n’est pas gelée, que rien n’y tourne et que sa branche n’a pas bougé depuis l’approbation ([délégation](../../workflow.md#validation-by-delegation)).

```figure
delegation-graph
```

Le harnais ou le modèle d’un rôle se change dans **Paramètres → Rôles** ou avec `wzdr role set` ([Étendre wzdr](extending.md)).

## À lire ensuite

- [Les exécutions](runs.md) — ce que fait une exécution.
- [Worktrees et fusion](worktrees-and-merge.md) — après la validation.
