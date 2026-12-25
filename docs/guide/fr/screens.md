# Les écrans

L’application est une page servie sur `127.0.0.1`, dans votre navigateur (`wzdr open`) ou dans l’application de bureau. La barre du haut mène à chaque écran.

```figure
screens-schema
```

## Autour de chaque écran

- **La barre** : Accueil (avec le nombre de choses qui vous attendent), Tableau, Projets, Mes cartes, Livrables, Lead, Paramètres (un point quand un incident est ouvert) et Docs.
- **Affichage** : la langue (anglais ou français), le thème (auto, clair, sombre ; auto suit le soleil au lieu que vous donnez), qui est connecté, et **Se déconnecter** (navigateur seulement ; il déconnecte tous les onglets).
- **La barre d’état** : le dispatcher (actif ou en pause, exécutions sur le plafond), les harnais (un suspendu peut être repris), le bac à sable et le lead.
- **La connexion** : `wzdr open` vous connecte ; sinon l’écran demande le code qu’il affiche, ou votre jeton.
- **Pas de serveur** (application de bureau) : elle dit s’il a été arrêté ou ne peut pas démarrer, et propose de réessayer.

![L’écran de connexion](../../html/images/fr/sign-in.webp)

## L’accueil

Ce qui vous attend, bloc par bloc : demandes, cartes à valider, à relire, gestes, à relancer, mentions, puis les cartes que le lead peut valider. Il porte les réponses données, vos notes, les sessions en cours et le journal de bord. Tant que l’installation est incomplète, il en montre les six étapes et leurs commandes ; sur un tableau vide, il propose de créer une première carte ou un projet.

![La page Accueil : ce qui vous attend](../../html/images/fr/home.webp)

## Le tableau

Les cinq colonnes, un couloir par projet (repliable). Glissez une carte pour la déplacer ; **Nouvelle carte** en crée une. Une vignette montre la priorité, qui tient la carte, si elle est gelée, approuvée, en cours ou fusionnée.

![Le tableau et ses cinq colonnes](../../html/images/fr/board.webp)

Un clic ouvre la **fiche** : description, pourquoi elle avance ou non, les changements de sa branche, la relecture, la validation, le gel, les sous-cartes, les commentaires, les exécutions avec leurs journaux, les demandes et gestes, et les fichiers livrés.

![La fiche d’une carte : raison, changements, validation, exécutions](../../html/images/fr/card.webp)

```figure
screens-graph
```

## Une demande

La page d’une demande : son contexte, ses options avec ce que chacune implique et laquelle est recommandée, les étapes ou critères, votre choix, les champs et vos mots.

![Une demande de décision et son formulaire](../../html/images/fr/request.webp)

## Mes cartes

Les cartes que vous tenez : à vous (gestes compris) ou à relire par vous.

![Mes cartes](../../html/images/fr/mine.webp)

## Les projets et un projet

La page **Projets** montre une tuile par projet, les archivés à part, et en crée un depuis le chemin d’un dépôt. La page d’un projet modifie son nom, son statut, sa description, sa branche principale, sa commande de vérification et sa façon de fusionner, ses liens et ses autres dépôts, et porte le cahier des charges avec historique, différences et restauration.

![La page Projets](../../html/images/fr/projects.webp)

![La page d’un projet](../../html/images/fr/project.webp)

## Les livrables

Les fichiers remis par les cartes, par projet : ouvrir dans un onglet, télécharger, copier le chemin ; les versions remplacées peuvent être affichées.

![La page Livrables](../../html/images/fr/deliverables.webp)

## Le lead

Le terminal du lead, dans l’application de bureau seulement. Dans un navigateur, il dit comment construire l’application ou lancer `wzdr lead start`.

![La page Lead dans un navigateur](../../html/images/fr/lead.webp)

## Les paramètres

Neuf pages pour vous et le lead : Général, Harnais, Rôles, Configuration, Incidents, Diagnostic, Consommation, Performance, Chronologie. [Chacune est décrite ici](settings-and-operations.md).

![Les paramètres généraux](../../html/images/fr/settings.webp)

## La documentation

Ce guide dans votre langue et les pages de référence en anglais, avec une recherche. Les mêmes pages sont dans `docs/html/`, lisibles depuis le disque sans réseau.

![L’onglet Docs](../../html/images/fr/docs.webp)

Une adresse qui ne mène à rien montre l’écran **Page introuvable** avec un retour.

## À lire ensuite

- [Les commandes](commands.md) — les mêmes gestes depuis un terminal.
