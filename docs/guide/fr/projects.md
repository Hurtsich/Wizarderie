# Les projets

Un **projet** est une application avec son dépôt : ses cartes forment un couloir du tableau.

```figure
projects-schema
```

## En enregistrer un

Depuis un dépôt, ou depuis la page **Projets** :

```sh
wzdr init --name demo --verify "make test"
wzdr project list
wzdr project show demo
```

Son **nom court** (ici `demo`), que les commandes prennent et qui nomme son dossier, est tiré du nom une fois pour toutes, à l’enregistrement : les accents tombent (`Épicerie d’été` donne `epicerie-d-ete`), et renommer le projet ne le change pas. Deux projets ne peuvent pas en partager un : donnez un autre nom au second.

Un projet a un état : Cadrage (`scoping`), Actif (`active`) ou Terminé (`done`), que vous seul posez, une description, une branche principale et une commande de vérification. Il peut être archivé quand aucune de ses cartes n’est ouverte (`wzdr project archive demo`, puis `unarchive`), et déclarer qu’il s’appuie sur un autre (`wzdr project link`).

## Plusieurs dépôts

Un projet dont les services vivent à part peut en porter plusieurs. Chaque carte en vise un.

```sh
wzdr project repo add demo --path ../demo-api --name api
wzdr project repo list demo
```

## Le cahier des charges

Chaque projet a un cahier des charges en Markdown, versionné. L’enregistrer nomme la version de départ, pour que deux personnes ne s’écrasent pas ; les agents trouvent la version courante dans `spec.md`.

Dans le navigateur, un brouillon modifié et non enregistré n’est pas perdu sans question : en suivant un lien, avec retour ou avant, au rechargement ou à la fermeture de l’onglet.

```sh
wzdr project spec demo
wzdr project spec demo --set spec.md --base 1 -m "add the export"
wzdr project spec demo --history
```

```figure
projects-graph
```

## Les livrables

Ce qu’une carte produit pour quelqu’un va dans `<home>/projects/<slug>/deliverables/<domain>/<element>/` ; les brouillons restent dans le dossier `work/` de la carte. Un nouveau fichier du même nom déplace l’ancien dans `versions/`. La page **Livrables** ouvre, télécharge et copie le chemin de chacun.

```sh
wzdr deliver 1 guide.md --element docs/guide --what "The user guide"
```

```figure
deliver-graph
```

## À lire ensuite

- [Les écrans](screens.md) — la page du projet.
- [Référence des livrables](../../deliverables.md) — l’organisation et les règles.
