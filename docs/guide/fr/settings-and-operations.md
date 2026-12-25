# Paramètres et opérations

Cette page décrit l’onglet **Paramètres**, le fonctionnement des incidents ouverts et la signification du terme « inconnu » dans la consommation. Toutes les vues d’opérations sont calculées à la volée à partir de l’état courant et n’écrivent jamais dans la base de données.

```figure
ops-schema
```

## L’onglet Paramètres, page par page

Seuls `user` et `lead` peuvent ouvrir **Paramètres** (les jetons d’agents reçoivent `403`). Le lead peut tout consulter en lecture seule ; seul `user` peut enregistrer des modifications.

| Page | Chemin | Ce qu’elle affiche |
|---|---|---|
| **Général** | `/settings` | Dispatcher (`dispatcher.paused`, `dispatcher.max_runs`, `run.max_secs`, `merge.verify_max_secs`, `runs.keep_days`), relecture (`delegation`, `review.cross_harness`), interface (`ui.language`, `ui.theme`, `ui.location`) et `lead.project`. |
| **Harnais** | `/settings/harnesses` | Chaque harnais enregistré : disponibilité et détail de la sonde, version, capacités de l’adaptateur, besoin réseau, commande de connexion, rôles actifs, fenêtres de quota et bouton pour lever une suspension. |
| **Rôles** | `/settings/roles` | Rôles intégrés et personnalisés : fonction, harnais, modèle, effort, prompt, compétences, `max_instances`, réseau, bac à sable et activation. Un rôle est désactivé plutôt que supprimé pour préserver l’historique. |
| **Configuration** | `/settings/configuration` | Vue en lecture seule de `<home>/config.toml` tel que chargé au démarrage du serveur (port, harnais du lead, montages/variables du bac à sable, programmes et modes d’authentification). Modifiez le fichier puis redémarrez (`wzdr stop` puis `wzdr serve --detach`) : tant que le fichier dit autre chose que ce que le serveur a lu, cette page, `wzdr doctor` et `wzdr setup` le disent. |
| **Incidents** | `/settings/incidents` | Incidents ouverts déduits de l’état courant du dispatcher, ainsi que les échecs comptés des 7 derniers jours. |
| **Diagnostic** | `/settings/diagnostic` | Contrôles ordonnés (`server`, `database`, `backup`, `dispatcher`, `sandbox`, `git`, `repo:<project>`, `harness:<id>`, `skills`, `lead`) avec statut `ok`, `warning` ou `failing` et la commande corrective éventuelle. |
| **Consommation** | `/settings/consumption` | Jetons (entrée, sortie, lecture/écriture de cache), coût et fenêtres de quota par harnais, rôle et jour local sur 1, 7 ou 30 jours (groupés avec le décalage UTC fixe du jour ; autour d’un changement d’heure, la coupure reste à ce décalage). |
| **Performance** | `/settings/performance` | Nombre, médiane, 9e décile et maximum (en secondes) pour le temps de cycle, les attentes de relecture, validation, fusion, réponse, les exécutions et les cartes fusionnées par jour local sur 7, 30 ou 90 jours (groupés avec le décalage UTC fixe du jour ; autour d’un changement d’heure, la coupure reste à ce décalage). |
| **Chronologie** | `/settings/timeline` | Journal des événements mis à jour en direct, du plus récent au plus ancien, 100 événements par page, filtrable par type (ou famille comme `run.`), carte, projet ou acteur. |

Les mêmes données d’opérations sont accessibles en ligne de commande via `wzdr ops harnesses`, `wzdr ops incidents`, `wzdr ops consumption`, `wzdr ops performance`, `wzdr ops diagnostic` et `wzdr events`.

La façon dont un projet fusionne ne se règle pas sur ces pages mais dans l’en-tête du projet (**Fusions**), ou par `wzdr project set <slug> --merge <local|pull_request>` ; seul `user` la change, et pas tant qu’une carte attend sa pull request. Une pull request demande un dépôt distant nommé `origin` et `gh` 2.45.0 ou plus récent, connecté : celui du `PATH`, ou celui que nomme `[forge] program` dans `config.toml`.

```figure
ops-graph
```

## Ce qu’est un incident

Un incident n’est **ni stocké ni acquitté** — il reste ouvert tant que sa cause demeure dans le dispatcher :

- **Carte en attente après échec** (`run_failed`) — une carte arrêtée sur `already_ran` après une exécution en échec qui attend une action humaine ou du lead.
- **Plafond de reprises atteint** (`rework_cap`) — une carte renvoyée trop souvent de relecture (`rework_cap_reached`).
- **Projet indisponible** (`project_not_ready`) — le dépôt d’un projet ne s’ouvre pas ou n’a pas sa branche principale.
- **Harnais indisponible ou suspendu** (`harness_unavailable`, `limit_reached`, `harness_suspended`) — un harnais utilisé par un rôle actif échoue à sa sonde, a atteint sa limite d’utilisation ou est suspendu après des erreurs consécutives. Un harnais sur lequel aucune exécution n’a jamais été lancée n’est pas un incident : c’est une étape d’installation, sur l’**Accueil**.
- **Bac à sable indisponible** (`sandbox_unavailable`) — l’autotest du bac à sable échoue alors qu’un rôle actif l’exige. Il se ferme seul dès que le bac à sable fonctionne à nouveau : le moteur cherche son programme à chaque tentative de lancement, sans redémarrage.

Les exécutions arrêtées par une personne, par un gel ou par l’arrêt du serveur, ainsi que les cartes en `Backlog` ou en attente d’une nouvelle tentative planifiée, ne sont pas des incidents. Lorsqu’un incident est ouvert, **Paramètres** affiche un point et **Incidents** indique leur nombre.

## Ce que signifie « inconnu » dans la consommation

Tous les harnais ne fournissent pas un coût monétaire par exécution (par exemple, `claude-code` indique un coût tandis que `hermes` et `agy` ne remontent que les jetons). wzdr ne remplace jamais un coût manquant par `0` :

- Lorsqu’aucune exécution d’un groupe n’a remonté de coût, le coût est affiché comme **inconnu**.
- Lorsque certaines exécutions ont remonté un coût et d’autres non, la somme est précédée d’**au moins**, avec le nombre d’exécutions sans coût.
- Si la requête atteint le plafond de `50 000` exécutions, la page signale que le résultat est tronqué (`truncated`).

## Pour aller plus loin

- [Référence du workflow](../../workflow.md#the-operations) — règles des projections et portes du dispatcher.
- [Harnais](harnesses.md) — comment chaque harnais remonte jetons, coûts et fenêtres de quota.
- [Référence CLI](../../cli.md) — options de `wzdr ops diagnostic`, `wzdr ops consumption` et `wzdr events`.
