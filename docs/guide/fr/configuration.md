# Configuration

Deux endroits gardent ce que vous pouvez changer : les **réglages** (dans la base du tableau, appliqués tout de suite) et **`config.toml`** (lu au démarrage du serveur).

```figure
config-schema
```

## Les réglages

Changez-les dans **Paramètres → Général** ou au terminal (vous seul le pouvez) :

```sh
wzdr setting list
wzdr setting set dispatcher.max_runs 4
```

| Clé | Défaut | Sens |
|---|---|---|
| `dispatcher.paused` | `off` | ne plus lancer d’exécutions de travail ni de relecture |
| `dispatcher.max_runs` | `3` | exécutions de travail et de relecture à la fois |
| `run.max_secs` | `10800` | durée maximale d’une exécution |
| `merge.verify_max_secs` | `3600` | durée maximale de la vérification avant fusion |
| `runs.keep_days` | `30` | durée de conservation des journaux d’exécution |
| `delegation` | `on` | le lead peut valider les cartes approuvées |
| `review.cross_harness` | `prefer` | `off`, `prefer`, `require` |
| `lead.project` | vide | projet par défaut du lead (vide : le premier) |
| `ui.language` | vide | `en`, `fr`, ou vide pour celle du système |
| `ui.theme` | vide | `auto` (vide), `light`, `dark` |
| `ui.location` | vide | `latitude,longitude`, pour le thème automatique ; jamais envoyé |

## config.toml

Il est dans `<home>`. Une section absente garde son défaut.

```toml
config_version = 2

[server]
port = 7717

[lead]
harness = "claude-code"

[sandbox]
mount = [{ path = "~/.cargo/bin", access = "ro" }]

[sandbox.env]
CARGO_TERM_COLOR = "never"

[harness.claude-code]
auth = "config_dir"

[forge]
program = "gh"
```

| Clé | Sens |
|---|---|
| `config_version` | format du fichier ; un ancien est migré, l’original gardé |
| `server.port` | port sur `127.0.0.1` |
| `lead.harness` | harnais du lead |
| `sandbox.mount` | dossiers en plus vus par le bac à sable (`path`, `access` : `ro` ou `rw`) |
| `sandbox.env` | variables posées dans le bac à sable |
| `harness.<id>.program` | chemin du programme du harnais |
| `harness.<id>.auth` | `config_dir` ou `token_file` |
| `forge.program` | programme de la forge, sinon `gh` |

```figure
config-graph
```

**Paramètres → Configuration** montre ce que le serveur a lu et dit quand le fichier a changé depuis.

## Les variables

| Variable | Sens |
|---|---|
| `WZDR_HOME` | le dossier de l’outil (défaut `~/.local/share/wzdr`) |
| `WZDR_URL` | le serveur auquel parle une commande |
| `WZDR_TOKEN` | le jeton employé (défaut : le vôtre, `<home>/token`) |
| `WZDR_LANG` | `fr` met la ligne de commande en français |

## Les champs d’un rôle

| Champ | Valeurs |
|---|---|
| `duty` | `work` ou `review` |
| `harness` | `claude-code`, `hermes`, `agy` |
| `model`, `effort` | vide : celui du harnais |
| `prompt`, `skills` | ce qu’on dit à l’exécution |
| `max_instances` | exécutions à la fois |
| `network` | `host` ou `none` |
| `sandbox` | `enforced` ou `off` |

## À lire ensuite

- [Paramètres et opérations](settings-and-operations.md) — les pages de **Paramètres**.
- [Sécurité](security.md) — ce qu’ouvrent les montages et le réseau.
