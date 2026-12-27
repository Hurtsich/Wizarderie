# Les exécutions

Une **exécution** (un « run ») est une session d’un agent sur une carte, lancée par le dispatcher dans un bac à sable.

```figure
runs-schema
```

## Pourquoi une carte attend

Chaque carte a exactement une raison de démarrer ou non. Demandez-la :

```sh
wzdr why 1
```

Elle peut être dans le « Backlog », gelée, attendre une réponse, une place libre (`dispatcher.max_runs`, le `max_instances` d’un rôle), un harnais indisponible ou suspendu, un bac à sable, ou votre validation. La liste complète est dans [la référence du flux](../../workflow.md#why-a-card-starts-or-does-not).

## Comment finit une exécution

Une exécution finit `succeeded`, `failed` ou `stopped`, avec une cause. La fin déplace l’exécution, jamais la carte : commits et commentaires restent.

```figure
runs-graph
```

| Fin | Exemples de cause | Ensuite |
|---|---|---|
| `succeeded` | livré, question posée, fusionné | le nouvel état de la carte décide |
| `failed`, la machine | temps dépassé, bac à sable, lancement | retenté une fois |
| `failed`, le harnais | connexion refusée, limite d’usage | le harnais est suspendu, puis retenté |
| `failed`, l’agent | rien de livré, outil refusé | rien ne démarre ; le lead est prévenu |
| `failed`, la fusion | conflit, vérification en échec | la carte retourne à son auteur |
| `stopped` | par vous, un gel, l’arrêt du serveur | repris ou relancé |

Pour donner une nouvelle chance à une carte après un échec : `wzdr card relaunch <id>`.

## Le gel

Un **gel** retient une carte dans sa colonne avec une raison ; une session en cours est priée de commiter ce qui tient et de finir. Il se lève à la main, ou seul quand les cartes citées sont faites et fusionnées, ou que la demande liée a sa réponse.

```sh
wzdr card freeze 1 -m "waits for the new API" --until-card 2
wzdr card unfreeze 1
```

```figure
freeze-graph
```

## Suivre une exécution

La fiche d’une carte montre ce que fait son agent, et **Voir le journal** ouvre le fil : ce qu’il dit, ses commandes avec leurs résultats repliés, les fichiers écrits, la fin ; le journal brut montre les lignes du harnais, leurs caractères invisibles écrits par leur code. Vous pouvez aussi lui écrire, ou l’arrêter :

```sh
wzdr runs --active
wzdr run log 1 --tail 50
wzdr run message 1 "Also update the README."
wzdr run stop 1
```

Un message est *écrit* à la session, *mis en file* quand la session ne l’a pas encore pris, ou *non remis* et gardé en commentaire. Le nombre de jetons d’une exécution compte ceux que le fournisseur relit dans son cache ; le coût apparaît quand le harnais le donne.

## À lire ensuite

- [Quand il a besoin de vous](asking-you.md) — une exécution qui demande.
- [Paramètres et opérations](settings-and-operations.md) — incidents et consommation.
