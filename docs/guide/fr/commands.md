# Les commandes

Tout ce que fait l’application est aussi une commande : `wzdr [--json] [--url <u>] <command>`. `--json` affiche le document de l’API ; `--help` sur toute commande liste ses options ; `WZDR_LANG=fr` met la ligne de commande en français. Codes de sortie : 0 fait, 1 refusé, 2 usage, 3 pas de serveur, 4 délai dépassé. Options et règles sont dans la [référence des commandes](../../cli.md).

```figure
commands-schema
```

```figure
commands-graph
```

## Le serveur et la machine

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr serve` | lancer le serveur (`--detach` en arrière-plan) |
| `wzdr stop` | l’arrêter ; les exécutions finissent d’abord |
| `wzdr status` | santé et dispatcher |
| `wzdr doctor` | vérifier le bac à sable, git, les harnais |
| `wzdr setup` | l’assistant d’installation |
| `wzdr open` | ouvrir la page, connecté |
| `wzdr token` | afficher votre jeton, pour un script |
| `wzdr backup` | copier le tableau dans `<home>/backups/` |
| `wzdr restore` | remettre une sauvegarde (serveur arrêté) |
| `wzdr skills` | ce que les sessions doivent lire |

## Les harnais

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr harness list` | leur état |
| `wzdr harness login` | en connecter un pour les agents |
| `wzdr harness resume` | lever une suspension |

## Les projets

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr init` | enregistrer le dépôt courant |
| `wzdr project list` | les lister |
| `wzdr project show` | en montrer un |
| `wzdr project set` | changer nom, branche, vérification, mode de fusion, statut |
| `wzdr project archive` | en mettre un à part |
| `wzdr project unarchive` | le faire revenir |
| `wzdr project link` | dire qu’il s’appuie sur un autre |
| `wzdr project unlink` | retirer ce lien |
| `wzdr project repo add` | ajouter un dépôt |
| `wzdr project repo list` | lister les autres dépôts |
| `wzdr project repo set` | changer sa branche ou sa vérification |
| `wzdr project repo remove` | en retirer un |
| `wzdr project spec` | lire, enregistrer ou restaurer le cahier des charges |

## Les cartes

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr board` | les cartes par colonne (`--mine` : les vôtres) |
| `wzdr card create` | créer une carte |
| `wzdr card show` | en montrer une |
| `wzdr card edit` | la modifier |
| `wzdr card take` | se l’attribuer |
| `wzdr card move` | la déplacer ; vers « Fait » (`done`), elle est validée |
| `wzdr card comment` | ajouter un commentaire |
| `wzdr card comments` | lire les commentaires |
| `wzdr card review` | donner un verdict |
| `wzdr card freeze` | la geler |
| `wzdr card unfreeze` | la dégeler |
| `wzdr card relaunch` | lui redonner une chance |
| `wzdr card archive` | l’ôter du tableau |
| `wzdr card propose` | proposer une carte (agents) |
| `wzdr card triage` | accepter ou écarter une proposition |
| `wzdr why` | pourquoi une carte avance ou non |
| `wzdr deliver` | remettre un fichier fini |

## Les exécutions

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr runs` | les lister (`--active`) |
| `wzdr run show` | en montrer un |
| `wzdr run log` | lire le flux du harnais |
| `wzdr run stop` | l’arrêter |
| `wzdr run message` | écrire à l’agent |

## Demander et répondre

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr request ask` | vous poser une question |
| `wzdr request list` | lister les demandes |
| `wzdr request show` | en lire une |
| `wzdr request answer` | répondre (vous seul) |
| `wzdr request applied` | dire ce qui en a été fait |
| `wzdr request withdraw` | la retirer |
| `wzdr gesture` | demander un geste humain |
| `wzdr awaiting` | ce qui vous attend |
| `wzdr note add` | écrire une note |
| `wzdr note list` | lister les notes |
| `wzdr note card` | faire une carte d’une note |
| `wzdr note discard` | l’écarter |
| `wzdr logbook` | les 12, 24 ou 72 dernières heures |

## Rôles et réglages

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr role list` | les rôles |
| `wzdr role show` | un rôle |
| `wzdr role set` | en créer ou modifier un |
| `wzdr role enable` | l’autoriser à tourner |
| `wzdr role disable` | ne plus le lancer |
| `wzdr setting list` | tous les réglages |
| `wzdr setting get` | un réglage |
| `wzdr setting set` | en changer un |

## L’exploitation

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr ops harnesses` | état et quotas des harnais |
| `wzdr ops incidents` | ce qui ne va pas |
| `wzdr ops consumption` | jetons et coût |
| `wzdr ops performance` | cycles et attentes |
| `wzdr ops diagnostic` | les vérifications du serveur |
| `wzdr events` | le journal |

## Le lead

| Commande | Ce qu’elle fait |
|---|---|
| `wzdr lead start` | lancer ici la session du lead |
| `wzdr wait` | attendre du nouveau |
| `wzdr inbox` | ce qui n’a pas encore été dit |
| `wzdr lead hook stop` | le hook de fin de tour du lead |
| `wzdr lead hook turn` | le hook de chaque tour du lead (Hermes) |

## À lire ensuite

- [Les écrans](screens.md) — les mêmes gestes dans l’application.
- [Configuration](configuration.md) — les réglages que ces commandes changent.
