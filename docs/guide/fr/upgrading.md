# Mise à niveau

Cette page explique comment mettre à niveau `wzdr` sur un même dossier personnel, ce qui est migré automatiquement, ce qui reste à votre charge, et comment sauvegarder et restaurer le tableau. Les détails complets figurent dans la [référence de mise à niveau](../../upgrading.md).

```figure
upgrade-schema
```

## Un nouveau binaire sur le même dossier

Arrêtez le serveur en cours, remplacez le binaire `wzdr`, puis relancez le serveur sur le même `<home>` (`WZDR_HOME`, par défaut `~/.local/share/wzdr`) :

```sh
wzdr stop
# replace the wzdr binary on your PATH
wzdr serve --detach
```

`wzdr stop` termine d’abord proprement les exécutions actives ; au redémarrage, le nouveau serveur relance leurs cartes, chacune dans la session où elle était — une exécution de Hermes arrêtée pendant son tout premier tour aussi : Hermes imprime l’identifiant de sa session dès le départ, et le tableau le garde dès qu’il paraît. Hermes retient aussi pendant cinq minutes une session coupée au milieu d’un tour : son exécution n’affiche rien pendant ce temps.

**Depuis la 0.3.0, si vous utilisez Hermes :** lancez `wzdr harness login hermes` une fois après la mise à niveau. D’ici là, Hermes est affiché comme indisponible et ses cartes attendent. Le fournisseur et la clé que vous aviez choisis sont conservés.

```figure
upgrade-graph
```

## Ce qui est mis à niveau pour vous

Avant que le serveur n’écoute, trois éléments de `<home>` sont vérifiés et mis à niveau automatiquement :

- **La base de données (`wzdr.db`).** Si des migrations sont en attente sur une base non vide, `wzdr` copie d’abord la base dans `<home>/backups/wzdr-before-<number>-<instant>.db`, puis applique chaque migration dans sa propre transaction. Vérifiez le numéro de schéma avec `wzdr status`.
- **La configuration (`config.toml`).** Les anciens fichiers `config_version` sont migrés vers le format courant en conservant l’original à côté sous le nom `config.toml.v<old>.bak`.
- **Les compétences intégrées (`<home>/skills/`).** Les compétences non modifiées sont remplacées. Si vous en avez édité une, votre fichier reste intact, le nouveau texte est écrit à côté sous `SKILL.md.new` et le lead est prévenu. Vos compétences personnalisées ne sont jamais touchées.

## Ce qui ne l’est pas

- **L’application de bureau.** Recompilez-la depuis le dépôt en même temps que le nouveau binaire `wzdr`.
- **Les harnais.** `claude-code`, `hermes` et `agy` se mettent à jour indépendamment ; `wzdr doctor` avertit si un harnais installé est plus ancien que la version minimale testée par son adaptateur.
- **Les connexions dédiées des harnais.** Renouvelez les jetons expirés avec `wzdr harness login <id>`.
- **Les dépôts de projets.** Rien n’est modifié dans vos dépôts en dehors de `.worktrees/` pendant les cartes actives.

## Sauvegarder à la main

Ne copiez jamais `wzdr.db` directement tant que le mode WAL de SQLite est actif, car des écritures récentes peuvent se trouver dans `wzdr.db-wal`. Utilisez toujours `wzdr backup` (fonctionne serveur démarré ou arrêté) :

```sh
wzdr backup
```

Cette commande écrit un instantané cohérent dans `<home>/backups/wzdr-manual-<instant>.db`. Contrairement aux sauvegardes quotidiennes (limitées aux 14 dernières), les sauvegardes manuelles ne sont jamais purgées automatiquement.

## Revenir en arrière

Pour restaurer une sauvegarde, arrêtez d’abord le serveur, lancez `wzdr restore`, puis redémarrez le serveur :

```sh
wzdr stop
wzdr restore /path/to/backup.db
wzdr serve --detach
```

`wzdr restore` sauvegarde d’abord la base actuelle dans `<home>/backups/wzdr-before-restore-<instant>.db` avant de la remplacer. Pour revenir à une version antérieure de `wzdr`, restaurez le fichier `wzdr-before-<number>-…` créé avant la mise à niveau et remettez l’ancien binaire en place avant de relancer le serveur.

## Pour aller plus loin

- [Référence de mise à niveau](../../upgrading.md) — liste des migrations, messages d’erreur et jeux de test `e2e_upgrade.rs`.
- [Référence CLI](../../cli.md) — `wzdr backup`, `wzdr restore` et `wzdr skills`.
- [Premiers pas](first-steps.md) — installer un nouveau dossier depuis zéro.
