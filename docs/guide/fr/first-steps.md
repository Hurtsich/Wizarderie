# Premiers pas

Cette page vous accompagne d’un binaire `wzdr` compilé jusqu’à la fusion de votre première carte sur `main`. Elle s’appuie sur `wzdr setup` pour préparer le dossier personnel, puis détaille la création, la relecture et la validation d’une carte.

## Avant de commencer

Vous avez besoin de `git`, de Node 24 ou plus récent (pour compiler l’interface) et, sous Linux, de `bubblewrap` (`bwrap`) pour le bac à sable. Assurez-vous que `wzdr` est dans votre `PATH`, ou appelez directement le binaire compilé.

## Configurer avec `wzdr setup`

Lancez l’assistant de configuration dans un dépôt git que vous souhaitez enregistrer comme projet :

```sh
wzdr setup
```

`wzdr setup` démarre le serveur local sur `127.0.0.1` s’il n’en tourne aucun sur ce dossier, puis enchaîne six étapes dans l’ordre :

1. **Bac à sable** — vérifie que `bwrap` s’exécute (ou qu’aucun rôle actif n’exige de bac à sable).
2. **Git** — vérifie que `git` est disponible.
3. **Lead** — choisit votre harnais interactif et écrit `[lead] harness` dans `config.toml` (en redémarrant le serveur si besoin).
4. **Agents** — lance `wzdr harness login <id>` pour au moins un harnais dédié aux agents autonomes.
5. **Rôles** — associe un harnais aux rôles actifs de travail et de relecture, et règle `review.cross_harness` sur `require` lorsque deux harnais sont disponibles.
6. **Projet** — enregistre le dépôt git courant (ou un autre chemin de votre choix), et demande un nom et une adresse de commit lorsque git n’en a pas pour lui.

Quand le bac à sable ne fonctionne pas, l’assistant s’arrête à la première étape : il dit pourquoi et ce qui le répare (le paquet, un réglage du noyau ; `sandbox-exec` sur macOS), et ne propose rien d’autre. Relancez `wzdr setup` après la réparation : il reprend à cet endroit.

Il vous prévient aussi lorsque le port est déjà pris par un autre serveur et en propose un libre, et propose de monter en lecture seule les outils de développement trouvés dans votre dossier personnel (`~/.cargo/bin`, par exemple), que le bac à sable cacherait sinon aux agents. Il se termine sur l’adresse de la page et propose de l’ouvrir, déjà connecté. Si vous avez donné à l’outil un dossier à lui, lancez l’`export WZDR_HOME=…` qu’il affiche avant toute autre commande dans ce terminal.

Pour consulter les six étapes sans rien modifier :

```sh
wzdr setup --status
```

Pour une configuration non interactive avec les valeurs par défaut, passez `--yes` avec `--lead` et `--agents` (ou configurez les rôles à la main après `wzdr serve --detach` et `wzdr init`).

## Ouvrir l’application

Ouvrez la page dans votre navigateur, déjà connecté (aucun jeton ne passe dans une adresse) :

```sh
wzdr open
```

L’application de bureau — la même page, avec le terminal du lead intégré — n’a pas encore d’installeur : construisez-la depuis un clone du dépôt, avec Node et, sur Linux, les bibliothèques système de Tauri (voir le CONTRIBUTING du dépôt). `make app` installe `wzdr` et, à côté, l’application `wzdr-app` ; puis lancez-la :

```sh
make app       # dans le clone, une fois, et de nouveau après une mise à jour
wzdr-app
```

L’application s’ouvre sur **Accueil**, qui affiche ce qui vous attend (demandes ouvertes, cartes à valider, cartes à relire, gestes et mentions non lues). L’onglet **Tableau** présente la ligne de votre projet et ses cinq colonnes.

## Créer et exécuter une carte

Depuis le dossier du dépôt, créez une carte dans `À faire` assignée à `worker` :

```sh
wzdr card create "Say hello" -d "Add hello.txt with a greeting." --assignee worker --status todo
```

Consultez le tableau et la raison pour laquelle une carte tourne ou attend :

```sh
wzdr board
wzdr why 1
```

Le dispatcher prend la carte, la passe en `En cours`, crée `.worktrees/card-1` sur la branche `card/1` et lance une exécution `worker` dans un bac à sable. Une fois le travail terminé, l’agent valide ses commits et déplace la carte vers `En relecture`.

## Relecture et validation

En `En relecture`, le dispatcher lance un rôle de relecture (sur un autre harnais lorsque `review.cross_harness` vaut `require` ou `prefer` avec un second harnais disponible). Si le relecteur approuve, la carte reste en `En relecture` avec le statut `Approuvée`.

Validez la carte (dans l’interface avec **Valider**, ou en ligne de commande) pour la passer en `Fait` :

```sh
wzdr card move 1 done
```

Lorsque `delegation` est activé, le lead peut valider les cartes approuvées à votre place tant que la branche n’a pas bougé depuis l’approbation.

Une fois la carte en `Fait`, la file de fusion rebase `card/1` sur `main`, exécute la commande de vérification du projet dans un bac à sable, avance `main` en avance rapide et nettoie le worktree et la branche. Vérifiez l’état final et arrêtez le serveur :

```sh
wzdr board
wzdr stop
```

## Pour aller plus loin

- [Concepts](concepts.md) — fonctionnement des colonnes, gels, demandes, gestes et file de fusion.
- [Harnais](harnesses.md) — connexion et comparaison entre Claude Code, Hermes et `agy`.
- [Référence CLI](../../cli.md) — toutes les commandes et options de `wzdr`.
