# Concepts

Cette page présente les briques de base de wzdr : le lead, les cartes, les rôles, la relecture par un autre harnais, le gel, les demandes, les gestes, les worktrees et les projets. L’ordre exact des règles et les codes HTTP figurent dans la [référence du workflow](../../workflow.md).

## Le lead

Le **lead** est une session interactive unique sur votre propre harnais, hébergée dans le terminal de l’application de bureau. Sans l’application, `wzdr lead start` lance la même session dans un terminal. Il s’exécute sur l’hôte (hors bac à sable) avec le jeton `lead`.

- Il cadre le travail, tient à jour la spécification des projets, crée des cartes, trie les propositions d’agents et traite les avis reçus via `wzdr wait` ou son hook d’arrêt/de tour.
- Lorsque `delegation` est actif, il valide les cartes approuvées à votre place sauf s’il en est l’auteur ou l’approbateur, ou si la branche a bougé depuis l’approbation ([règles de délégation](../../workflow.md#validation-by-delegation)).
- À noter : le réveil automatique du lead par sa veille n’a pas encore été vérifié en essai réel sur chacun des trois harnais.

## Une carte et ses cinq colonnes

Chaque carte appartient à un projet et circule entre cinq colonnes :

```text
backlog --> todo --> in_progress --> review --> done --> (merged)
                         ^              |
                         +-- changes ---+
```

- **Backlog** — travail planifié ; le dispatcher n’y lance jamais d’exécution. Les propositions d’agents (`wzdr card propose`) arrivent ici jusqu’à ce que vous ou le lead les acceptiez ou les écartiez.
- **À faire** (`todo`) — prête à être prise par le dispatcher pour son assigné.
- **En cours** (`in_progress`) — en cours de réalisation dans `.worktrees/card-<id>` sur la branche `card/<id>`.
- **En relecture** (`review`) — en attente d’un verdict (`approve` ou `changes`). Un verdict `Corrections demandées` renvoie la carte en `En cours` et compte un tour de reprise (après deux tours, le troisième ne relance plus automatiquement).
- **Fait** (`done`) — validée par vous ou par le lead ; la file de fusion la prend en charge. Rouvrir une carte `Fait` efface sa validation, son verdict et son enregistrement de fusion.

## Rôles et instances

Un **rôle** définit une fonction (`work` ou `review`), un harnais, éventuellement un modèle et un effort, un prompt, une liste de compétences, un plafond `max_instances`, un mode réseau (`host` ou `none`) et un réglage de bac à sable (`enforced` ou `off`). Les rôles intégrés sont `worker`, `researcher` et `qc`.

Chaque exécution lancée prend le plus petit numéro d’instance libre de son rôle (comme `worker-1`). Une carte peut aussi être assignée directement à `user` ou `lead`, auquel cas le dispatcher attend cet acteur.

## La relecture par un autre harnais

Le réglage `review.cross_harness` détermine si le relecteur peut tourner sur le même harnais que la dernière exécution de travail de la carte :

| Valeur | Effet |
|---|---|
| `off` | Tout rôle de relecture disponible peut relire. |
| `prefer` | Le dispatcher choisit un rôle de relecture sur un autre harnais s’il en existe un disponible, sinon se rabat sur un autre. |
| `require` | Une relecture depuis le harnais de l’auteur est refusée (`403`). |

L’utilisateur et le lead sont indépendants de tout harnais.

## Le gel

Geler une carte (`wzdr card freeze`) la maintient dans sa colonne avec un motif et empêche le dispatcher de lancer de nouvelles exécutions dessus. Une session déjà active est prévenue sur son entrée ou sa boîte de réception de commiter ce qui est sain et de terminer son tour (`stopped` / `frozen`, non compté comme un échec).

Un gel se lève automatiquement lorsque les cartes listées sont `Fait` et fusionnées (ou `Fait` pour un geste) et/ou lorsqu’une demande liée reçoit une réponse ou est retirée, ou manuellement via `wzdr card unfreeze`.

## Demandes et gestes

Lorsqu’un agent a besoin d’une intervention humaine, il ne devine pas :

- **Demande** (`wzdr request ask`) — un formulaire structuré (`decision` avec 2 à 5 options dont une recommandée, `trial` avec étapes, ou `validation`) affiché sur **Accueil**. Seul `user` peut y répondre. Avec `--freeze`, la carte attend la réponse ; ensuite un acteur la marque `wzdr request applied`.
- **Geste** (`wzdr gesture`) — une carte assignée à `user` dans `À faire` pour ce que seul un humain peut faire (installer un paquet, se connecter, brancher un appareil). La passer en `Fait` l’achève sans fusion et dégèle toute carte qui l’attendait.

## Lire avant de valider, suivre une exécution

Le panneau d’une carte montre ce qu’elle change, juste au-dessus de ses boutons. La section **Changements** liste les commits de la branche `card/<id>` et les fichiers, avec le nombre de lignes ajoutées et retirées ; un clic sur un fichier déplie ses lignes. Avant la fusion, la branche est comparée à la branche principale ; après, la section garde ce que la fusion a apporté. Seuls les commits s’y voient : ce qu’un agent n’a pas encore commité n’y est pas.

Pendant qu’un agent travaille, une ligne dit ce qu’il fait (« lance les tests », « modifie cart.py ») sur la vignette, dans le panneau et sur **Accueil**. **Voir le journal** ouvre le fil d’une exécution, le même quel que soit le harnais : ce que l’agent dit, ses commandes et leur résultat replié, les fichiers qu’il a écrits, la fin. **Voir le journal brut** montre les lignes du harnais telles quelles.

Le total de jetons d’une exécution compte ceux que le fournisseur relit dans son cache, souvent la plus grande part. Le coût suit quand le harnais le donne.

## Un worktree, une carte et la file de fusion

Chaque carte dispose de son propre worktree dans `.worktrees/card-<id>` et de la branche `card/<id>`. Une fois validée en `Fait`, la file de fusion traite les fusions une par une par projet :

1. Rebase `card/<id>` sur la branche principale du projet dans un worktree dédié à la fusion.
2. Exécute la commande de vérification du projet dans un bac à sable. Sans commande de vérification, les cartes sont fusionnées sans vérification.
3. Avance la branche principale en avance rapide et supprime le worktree, le magasin d’objets privé et la branche (uniquement si tout est propre et fusionné).

Si la branche est en conflit, contient des fichiers non commités ou échoue à la commande de vérification, la carte retourne en `En cours` avec le détail de l’échec. Un fichier oublié est attrapé plus tôt : un agent ne peut pas passer sa carte en relecture tant que son worktree n’est pas propre.

## Une pull request à la place d’une fusion

Un projet peut proposer ses cartes à sa forge au lieu de les fusionner sur votre machine : dans l’en-tête du projet, **Fusions : par une pull request** (le choix est le vôtre ; `local` est le réglage par défaut).

Ce qui change : une carte validée est poussée sur le dépôt distant `origin` et sa pull request est ouverte avec votre propre connexion `gh`. La carte reste `Fait`, attend, et **n’est intégrée qu’une fois la pull request fusionnée sur la forge** — un acte que fait une personne, là-bas. Sa vignette et son panneau y mènent, et sa raison dit quand quelque chose bloque. Fermée sans fusion, elle retourne à son auteur.

Ce qui ne change pas : la relecture par une autre instance, et votre validation.

Avant de basculer un projet :

- Le titre et la description de la carte partent vers la forge, où `#12` et `@name` ont le sens que la forge leur donne : un lien, une notification.
- Les branches restent sur la forge après la fusion, sauf si la forge est réglée pour les supprimer.
- Un « squash » fait par la forge est signé avec l’adresse que montre le compte de la forge.
- La vérification du projet a tourné à l’ouverture de la pull request, pas sur ce que la forge fusionne ensuite.

Les étapes exactes et chaque refus figurent dans la [référence du workflow](../../workflow.md#a-merge-by-pull-request).

## Projets et spécification

Un **projet** correspond à une application dotée d’un dépôt principal (`wzdr init`), éventuellement liée à d’autres projets (`wzdr project link`) ou complétée par d’autres dépôts de services (`wzdr project repo add`). Chaque carte vise un dépôt.

Chaque projet possède une spécification Markdown versionnée (`wzdr project spec`). L’enregistrement exige le numéro `base_version` courant pour éviter qu’une édition n’en écrase une autre ; les exécutions actives reçoivent la version courante sous forme de fichier `spec.md` dans leur dossier de contexte.

## Pour aller plus loin

- [Référence du workflow](../../workflow.md) — matrice complète des acteurs, portes du dispatcher et fins d’exécution.
- [Paramètres et opérations](settings-and-operations.md) — configurer le tableau et suivre sa santé.
- [Sécurité](security.md) — limites du bac à sable et portée des jetons.
