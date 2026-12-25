# Étendre wzdr

Cette page explique comment ajouter un rôle ou une compétence sur votre propre tableau, et où contribuer un nouvel adaptateur de harnais ou une nouvelle page dans le dépôt.

```figure
extending-schema
```

## Un rôle à vous

Les rôles sont enregistrés dans la base de données et peuvent être créés ou modifiés depuis **Paramètres -> Rôles** ou avec `wzdr role set`. Un nouveau rôle exige `--duty` (`work` ou `review`) et `--harness` :

```sh
wzdr role set reviewer-fast --duty review --harness agy --max-instances 1
```

Vous pouvez aussi préciser `--model`, `--effort`, `--prompt`, `--skill` (répétable), `--network` (`host` ou `none`) et `--sandbox` (`enforced` ou `off`). Un rôle sans accès réseau ne peut pas utiliser un harnais dont l’adaptateur déclare `needs_network: true`.

Pour cesser de lancer un rôle sans perdre l’historique des exécutions passées, désactivez-le :

```sh
wzdr role disable reviewer-fast
```

```figure
extending-graph
```

## Une compétence à vous

Les compétences intégrées sont copiées dans `<home>/skills/<name>/SKILL.md` au démarrage du serveur. Pour ajouter la vôtre, créez un fichier `<home>/skills/<name>/SKILL.md` avec l’en-tête YAML à quatre clés décrit dans [skills/README.md](../../../skills/README.md) :

```yaml
---
name: my-skill
description: One-line summary of when and why to use this skill.
read: always
duty: work
---
```

- `read` vaut `always` (inclus dans le prompt de chaque exécution correspondante) ou `when <case>` (listé pour que l’agent le lise au besoin).
- `duty` vaut `work`, `review` ou `any`.

Les mises à niveau n’écrasent ni ne suppriment jamais vos compétences personnalisées. Les limites de taille (`8 000` octets par fichier, `12 000` octets au total pour les compétences `read: always` d’une même fonction) sont vérifiées par :

```sh
wzdr skills
```

## Où iraient un nouveau harnais ou une nouvelle page

Ajouter un nouvel adaptateur de harnais ou une nouvelle page dans l’application relève du code du dépôt :

- **Nouvel adaptateur de harnais** — implémentez `wzdr_harness::Harness` dans `crates/wzdr-harness/src/<id>.rs`, enregistrez-le dans `HarnessSet::standard`, ajoutez des tests hors ligne sous `crates/wzdr-harness/tests/` et documentez-le dans `docs/harnesses/<id>.md` ([Adaptateurs de harnais](../../harnesses/README.md)).
- **Nouvelle page d’application** — ajoutez la route et la vue sous `app/src/`, gardez les types API générés depuis `openapi.json` via `make types` et ajoutez les traductions dans `app/src/i18n/en.json` et `app/src/i18n/fr.json`.

Avant de contribuer du code, lisez [CONTRIBUTING.md](../../../CONTRIBUTING.md) pour les frontières entre crates, les portes de vérification (`make check`, `make build`, `make e2e`) et les règles de documentation.

## Pour aller plus loin

- [Harnais](harnesses.md) — fonctionnement comparé des adaptateurs existants.
- [Référence des adaptateurs](../../harnesses/README.md) — méthodes du trait `Harness` et protocole de la boîte de réception.
- [CONTRIBUTING.md](../../../CONTRIBUTING.md) — règles du dépôt et portes de qualité.
