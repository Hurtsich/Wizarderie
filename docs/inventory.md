# Inventory

Every screen, command, setting and notion of the application, and the page of the guide that explains it, in
both languages. `crates/wzdr/tests/guide.rs` fails when the code holds a screen, a command, a settings page,
a setting, a `config.toml` key that has no row here, and when a row's words are not on its page. `\|` never occurs.

| Kind | Item | Page | Found by (en) | Found by (fr) |
|---|---|---|---|---|
| screen | / | screens | ## Home | ## L’accueil |
| screen | /board | screens | ## Board | ## Le tableau |
| screen | /projects | screens | ## Projects and a project | ## Les projets et un projet |
| screen | /projects/:slug | screens | project's page | La page d’un projet |
| screen | /mine | screens | ## Mine | ## Mes cartes |
| screen | /requests/:id | screens | ## A request | ## Une demande |
| screen | /deliverables | screens | ## Deliverables | ## Les livrables |
| screen | /lead | screens | ## Lead | ## Le lead |
| screen | /settings | screens | ## Settings | ## Les paramètres |
| screen | /settings/:tab | screens | Nine pages | Neuf pages |
| screen | /settings/* | screens | ## Settings | ## Les paramètres |
| screen | /docs | screens | ## Docs | ## La documentation |
| screen | /docs/* | screens | ## Docs | ## La documentation |
| screen | /index.html | screens | ## Home | ## L’accueil |
| screen | * | screens | Page not found | Page introuvable |
| screen | card panel | screens | **card panel** | **fiche** |
| screen | sign-in | screens | **Sign in** | **La connexion** |
| screen | no connection | screens | **No connection** | **Pas de serveur** |
| screen | status bar | screens | **The status bar** | **La barre d’état** |
| screen | display menu | screens | **Display** | **Affichage** |
| screen | installation steps | screens | installation is incomplete | installation est incomplète |
| settings page | general | settings-and-operations | **General** | **Général** |
| settings page | harnesses | settings-and-operations | **Harnesses** | **Harnais** |
| settings page | roles | settings-and-operations | **Roles** | **Rôles** |
| settings page | configuration | settings-and-operations | **Configuration** | **Configuration** |
| settings page | incidents | settings-and-operations | **Incidents** | **Incidents** |
| settings page | diagnostic | settings-and-operations | **Diagnostic** | **Diagnostic** |
| settings page | consumption | settings-and-operations | **Consumption** | **Consommation** |
| settings page | performance | settings-and-operations | **Performance** | **Performance** |
| settings page | timeline | settings-and-operations | **Time line** | **Chronologie** |
| command | wzdr serve | commands | `wzdr serve` | `wzdr serve` |
| command | wzdr stop | commands | `wzdr stop` | `wzdr stop` |
| command | wzdr status | commands | `wzdr status` | `wzdr status` |
| command | wzdr doctor | commands | `wzdr doctor` | `wzdr doctor` |
| command | wzdr token | commands | `wzdr token` | `wzdr token` |
| command | wzdr open | commands | `wzdr open` | `wzdr open` |
| command | wzdr backup | commands | `wzdr backup` | `wzdr backup` |
| command | wzdr restore | commands | `wzdr restore` | `wzdr restore` |
| command | wzdr init | commands | `wzdr init` | `wzdr init` |
| command | wzdr project list | commands | `wzdr project list` | `wzdr project list` |
| command | wzdr project show | commands | `wzdr project show` | `wzdr project show` |
| command | wzdr project set | commands | `wzdr project set` | `wzdr project set` |
| command | wzdr project archive | commands | `wzdr project archive` | `wzdr project archive` |
| command | wzdr project unarchive | commands | `wzdr project unarchive` | `wzdr project unarchive` |
| command | wzdr project link | commands | `wzdr project link` | `wzdr project link` |
| command | wzdr project unlink | commands | `wzdr project unlink` | `wzdr project unlink` |
| command | wzdr project repo add | commands | `wzdr project repo add` | `wzdr project repo add` |
| command | wzdr project repo list | commands | `wzdr project repo list` | `wzdr project repo list` |
| command | wzdr project repo set | commands | `wzdr project repo set` | `wzdr project repo set` |
| command | wzdr project repo remove | commands | `wzdr project repo remove` | `wzdr project repo remove` |
| command | wzdr project spec | commands | `wzdr project spec` | `wzdr project spec` |
| command | wzdr board | commands | `wzdr board` | `wzdr board` |
| command | wzdr card create | commands | `wzdr card create` | `wzdr card create` |
| command | wzdr card show | commands | `wzdr card show` | `wzdr card show` |
| command | wzdr card edit | commands | `wzdr card edit` | `wzdr card edit` |
| command | wzdr card take | commands | `wzdr card take` | `wzdr card take` |
| command | wzdr card move | commands | `wzdr card move` | `wzdr card move` |
| command | wzdr card comment | commands | `wzdr card comment` | `wzdr card comment` |
| command | wzdr card comments | commands | `wzdr card comments` | `wzdr card comments` |
| command | wzdr card review | commands | `wzdr card review` | `wzdr card review` |
| command | wzdr card freeze | commands | `wzdr card freeze` | `wzdr card freeze` |
| command | wzdr card unfreeze | commands | `wzdr card unfreeze` | `wzdr card unfreeze` |
| command | wzdr card relaunch | commands | `wzdr card relaunch` | `wzdr card relaunch` |
| command | wzdr card archive | commands | `wzdr card archive` | `wzdr card archive` |
| command | wzdr card propose | commands | `wzdr card propose` | `wzdr card propose` |
| command | wzdr card triage | commands | `wzdr card triage` | `wzdr card triage` |
| command | wzdr why | commands | `wzdr why` | `wzdr why` |
| command | wzdr ops harnesses | commands | `wzdr ops harnesses` | `wzdr ops harnesses` |
| command | wzdr ops incidents | commands | `wzdr ops incidents` | `wzdr ops incidents` |
| command | wzdr ops consumption | commands | `wzdr ops consumption` | `wzdr ops consumption` |
| command | wzdr ops performance | commands | `wzdr ops performance` | `wzdr ops performance` |
| command | wzdr ops diagnostic | commands | `wzdr ops diagnostic` | `wzdr ops diagnostic` |
| command | wzdr events | commands | `wzdr events` | `wzdr events` |
| command | wzdr runs | commands | `wzdr runs` | `wzdr runs` |
| command | wzdr run show | commands | `wzdr run show` | `wzdr run show` |
| command | wzdr run log | commands | `wzdr run log` | `wzdr run log` |
| command | wzdr run stop | commands | `wzdr run stop` | `wzdr run stop` |
| command | wzdr run message | commands | `wzdr run message` | `wzdr run message` |
| command | wzdr request ask | commands | `wzdr request ask` | `wzdr request ask` |
| command | wzdr request show | commands | `wzdr request show` | `wzdr request show` |
| command | wzdr request answer | commands | `wzdr request answer` | `wzdr request answer` |
| command | wzdr request applied | commands | `wzdr request applied` | `wzdr request applied` |
| command | wzdr request withdraw | commands | `wzdr request withdraw` | `wzdr request withdraw` |
| command | wzdr request list | commands | `wzdr request list` | `wzdr request list` |
| command | wzdr role list | commands | `wzdr role list` | `wzdr role list` |
| command | wzdr role show | commands | `wzdr role show` | `wzdr role show` |
| command | wzdr role set | commands | `wzdr role set` | `wzdr role set` |
| command | wzdr role enable | commands | `wzdr role enable` | `wzdr role enable` |
| command | wzdr role disable | commands | `wzdr role disable` | `wzdr role disable` |
| command | wzdr setting list | commands | `wzdr setting list` | `wzdr setting list` |
| command | wzdr setting get | commands | `wzdr setting get` | `wzdr setting get` |
| command | wzdr setting set | commands | `wzdr setting set` | `wzdr setting set` |
| command | wzdr harness list | commands | `wzdr harness list` | `wzdr harness list` |
| command | wzdr harness resume | commands | `wzdr harness resume` | `wzdr harness resume` |
| command | wzdr harness login | commands | `wzdr harness login` | `wzdr harness login` |
| command | wzdr wait | commands | `wzdr wait` | `wzdr wait` |
| command | wzdr inbox | commands | `wzdr inbox` | `wzdr inbox` |
| command | wzdr setup | commands | `wzdr setup` | `wzdr setup` |
| command | wzdr skills | commands | `wzdr skills` | `wzdr skills` |
| command | wzdr lead hook stop | commands | `wzdr lead hook stop` | `wzdr lead hook stop` |
| command | wzdr lead hook turn | commands | `wzdr lead hook turn` | `wzdr lead hook turn` |
| command | wzdr lead start | commands | `wzdr lead start` | `wzdr lead start` |
| command | wzdr gesture | commands | `wzdr gesture` | `wzdr gesture` |
| command | wzdr awaiting | commands | `wzdr awaiting` | `wzdr awaiting` |
| command | wzdr note add | commands | `wzdr note add` | `wzdr note add` |
| command | wzdr note list | commands | `wzdr note list` | `wzdr note list` |
| command | wzdr note card | commands | `wzdr note card` | `wzdr note card` |
| command | wzdr note discard | commands | `wzdr note discard` | `wzdr note discard` |
| command | wzdr logbook | commands | `wzdr logbook` | `wzdr logbook` |
| command | wzdr deliver | commands | `wzdr deliver` | `wzdr deliver` |
| setting | delegation | configuration | `delegation` | `delegation` |
| setting | review.cross_harness | configuration | `review.cross_harness` | `review.cross_harness` |
| setting | dispatcher.max_runs | configuration | `dispatcher.max_runs` | `dispatcher.max_runs` |
| setting | dispatcher.paused | configuration | `dispatcher.paused` | `dispatcher.paused` |
| setting | run.max_secs | configuration | `run.max_secs` | `run.max_secs` |
| setting | merge.verify_max_secs | configuration | `merge.verify_max_secs` | `merge.verify_max_secs` |
| setting | runs.keep_days | configuration | `runs.keep_days` | `runs.keep_days` |
| setting | lead.project | configuration | `lead.project` | `lead.project` |
| setting | ui.language | configuration | `ui.language` | `ui.language` |
| setting | ui.theme | configuration | `ui.theme` | `ui.theme` |
| setting | ui.location | configuration | `ui.location` | `ui.location` |
| config.toml | config_version | configuration | `config_version` | `config_version` |
| config.toml | server.port | configuration | `server.port` | `server.port` |
| config.toml | lead.harness | configuration | `lead.harness` | `lead.harness` |
| config.toml | sandbox.mount | configuration | `sandbox.mount` | `sandbox.mount` |
| config.toml | sandbox.env | configuration | `sandbox.env` | `sandbox.env` |
| config.toml | harness.<id>.program | configuration | `harness.<id>.program` | `harness.<id>.program` |
| config.toml | harness.<id>.auth | configuration | `harness.<id>.auth` | `harness.<id>.auth` |
| config.toml | forge.program | configuration | `forge.program` | `forge.program` |
| variable | WZDR_HOME | configuration | `WZDR_HOME` | `WZDR_HOME` |
| variable | WZDR_URL | configuration | `WZDR_URL` | `WZDR_URL` |
| variable | WZDR_TOKEN | configuration | `WZDR_TOKEN` | `WZDR_TOKEN` |
| variable | WZDR_LANG | configuration | `WZDR_LANG` | `WZDR_LANG` |
| notion | lead | concepts | ## The lead | ## Le lead |
| notion | card and columns | concepts | ## A card and its five columns | ## Une carte et ses cinq colonnes |
| notion | proposal | concepts | **proposes** | **propose** |
| notion | sub-card | concepts | sub-card | sous-carte |
| notion | role and instance | roles-and-review | ## Roles and instances | ## Rôles et instances |
| notion | review by another harness | roles-and-review | `review.cross_harness` | `review.cross_harness` |
| notion | delegation | roles-and-review | ## Who validates | ## Qui valide |
| notion | run | runs | A **run** | Un **run** |
| notion | why a card waits | runs | ## Why a card waits | ## Pourquoi une carte attend |
| notion | how a run ends | runs | ## How a run ends | ## Comment finit un run |
| notion | freeze | runs | ## Freeze | ## Le gel |
| notion | request | asking-you | ## Requests | ## Les demandes |
| notion | gesture | asking-you | ## Gestures | ## Les gestes |
| notion | mention | asking-you | ## Mentions and notes | ## Mentions et notes |
| notion | note | asking-you | **note** | **note** |
| notion | logbook | asking-you | **logbook** | **journal de bord** |
| notion | worktree | worktrees-and-merge | **worktree** | **worktree** |
| notion | merge queue | worktrees-and-merge | ## The merge queue | ## La file de fusion |
| notion | pull request | worktrees-and-merge | ## A pull request instead | ## Une pull request à la place |
| notion | project | projects | A **project** | Un **projet** |
| notion | specification | projects | ## The specification | ## Le cahier des charges |
| notion | deliverable | projects | ## Deliverables | ## Les livrables |
| notion | harness | harnesses | claude-code | claude-code |
| notion | sandbox | security | sandbox | bac à sable |
| notion | tokens and sessions | security | token | jeton |
| notion | skill | extending | SKILL.md | SKILL.md |
| notion | adapter | extending | adapter | adaptateur |
| notion | incident | settings-and-operations | ## What an incident is | ## Ce qu’est un incident |
| notion | consumption | settings-and-operations | consumption | consumption |
| notion | backup and restore | upgrading | wzdr restore | wzdr restore |
| notion | installation | first-steps | ## Install | ## Installer |
