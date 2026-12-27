# Harnais

Cette page compare les trois adaptateurs de harnais fournis avec wzdr — `claude-code`, `hermes` et `agy` — et renvoie vers la page de référence de chacun. Tous s’exécutent dans le bac à sable avec une connexion dédiée à l’outil, distincte de vos sessions personnelles.

```figure
harnesses-schema
```

## Les trois, côte à côte

| | `claude-code` | `hermes` | `agy` |
|---|---|---|---|
| **Commande de connexion** | `wzdr harness login claude-code` | `wzdr harness login hermes` | `wzdr harness login agy` |
| **Version minimale mesurée** | 2.1.341 | 0.23.6 | 1.5.28 |
| **Identifiant dans `<home>`** | `<home>/harness/claude-code` (`.credentials.json` ou `token` en mode `token_file`) | `<home>/harness/hermes/home` (copié par carte dans `cards/card-<id>/home`) | `<home>/harness/agy/home` (`.gemini/antigravity-cli/antigravity-oauth-token`) |
| **Messages en cours de route** | `Steer::Stdin` (écrits sur le tube d’entrée ouvert) | `Steer::InboxFile` (un plugin lit `<run>/steer/inbox` après chaque appel d’outil) | `Steer::InboxFile` (un plugin lit `<run>/steer/inbox` avant chaque appel au modèle) |
| **Cycle de vie du processus** | Processus unique pour toute l’exécution | Quitte après chaque tour ; relancé avec reprise pour les relances | Quitte après chaque tour ; relancé avec reprise pour les relances |
| **Reprise de session** | Oui | Oui (un tour coupé est d’abord abandonné) | Oui (tant que la conversation subsiste) |
| **Usage et coût** | Jetons et coût propre à l’exécution | Jetons uniquement (coût inconnu) | Jetons de la conversation racine uniquement (coût inconnu) |
| **Fenêtres de quota** | Depuis `rate_limit_event` dans le flux de sortie | Aucune | Interrogées via `agy usage --json` |
| **Réseau requis** | Oui (`host`) | Oui (`host`) | Oui (`host`) |

Vérifiez quels harnais sont installés, assez récents et connectés sur votre machine avec :

```sh
wzdr doctor
wzdr harness list
```

```figure
harnesses-graph
```

## Ce que chacun peut et ne peut pas faire

- **Isolation par bac à sable :** tous trois tournent dans le bac à sable lorsque le rôle a `sandbox = enforced`. Rien de vos dossiers personnels `~/.claude`, `~/.hermes` ou de votre état `agy` n’est monté.
- **Remise des messages :** `claude-code` reçoit les messages directement sur son entrée standard (`written` ; `queued`, ou non remis, quand la session ne lit pas pendant cinq secondes). `hermes` et `agy` les reçoivent via `<run>/steer/inbox` (`queued`), lus à l’appel suivant ; tout message encore présent à la fin de l’exécution est consigné comme non remis.
- **Un autre fournisseur ou une autre clé pour Hermes :** la connexion ne demande un fournisseur et un modèle que si le dossier Hermes de l’outil n’en a pas ; une seconde connexion ne les redemande donc pas. Supprimez `<home>/harness/hermes/home/config.yaml`, puis relancez `wzdr harness login hermes` dans un terminal : l’écran de Hermes s’ouvre.
- **Veille du lead :** le réveil automatique de la session interactive du lead par sa veille n’a pas encore été vérifié en essai réel sur les trois harnais.
- **Relecture croisée :** avec au moins deux harnais disponibles et `review.cross_harness = require`, chaque carte est relue par un autre harnais que celui de son auteur.

## Consommation et fenêtres de quota

- Les relevés de quota sont interrogés au plus une fois toutes les 30 minutes (`QUOTA_POLL_SECS = 1800`) et uniquement pour les harnais ayant tourné dans les dernières 24 heures (`QUOTA_IDLE_SECS = 86400`).
- Un relevé illisible conserve le relevé précédent avec son âge plutôt que de l’effacer.
- Dans **Paramètres -> Consommation** (et `wzdr ops consumption`), les harnais qui ne remontent pas de coût (`hermes`, `agy`) apparaissent avec un coût **inconnu**, jamais `0`.

## Pages de référence

- [Adaptateur Claude Code](../../harnesses/claude-code.md) — options CLI, `config_dir` vs `token_file`, restrictions d’outils.
- [Adaptateur Hermes](../../harnesses/hermes.md) — environnement figé, dossiers par carte, `settings.sum`, plugin de guidage.
- [Adaptateur Antigravity (`agy`)](../../harnesses/agy.md) — stockage du jeton sur fichier, hook `PreInvocation`, `agy usage --json`.
- [Vue d’ensemble des adaptateurs](../../harnesses/README.md) — trait `Harness` et harnais intégrés `fake` / `fake-oneshot`.

## Pour aller plus loin

- [Sécurité](security.md) — emplacement de chaque identifiant dans le bac à sable.
- [Paramètres et opérations](settings-and-operations.md) — consulter l’état des harnais, les quotas et la consommation.
- [Premiers pas](first-steps.md) — connecter un harnais avec `wzdr setup`.
