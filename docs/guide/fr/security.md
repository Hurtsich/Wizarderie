# Sécurité

Cette page résume ce qu’un agent dans son bac à sable peut voir, ce que le bac à sable laisse volontairement ouvert et où se trouvent les identifiants et jetons. Pour la spécification complète, consultez la [référence sécurité](../../security.md).

```figure
security-schema
```

## Ce que voit un agent

Les agents autonomes tournent dans un bac à sable (`bubblewrap` sous Linux ; `sandbox-exec` expérimental et non vérifié sous macOS). Parti d’un système de fichiers vide et d’un environnement nettoyé, le bac à sable ne monte que le nécessaire :

- **Chemins système** (`/usr`, `/etc`, `/bin`, `/sbin`, `/lib`, `/lib64`), en lecture seule, plus un `/proc`, `/dev` et `/home/agent` en mémoire neufs.
- **Le dépôt de la carte**, en lecture seule, avec les fichiers `.env*` à sa racine masqués comme vides (les autres projets et les autres dépôts du même projet ne sont **pas** montés).
- **Le worktree de la carte**, son magasin d’objets privé et sa référence de branche, en lecture-écriture pour une exécution de travail (la relecture reçoit un worktree jetable séparé).
- **Les dossiers de contexte, temporaire, de travail et de guidage** de cette exécution, plus les livrables du projet (lecture seule) et `/opt/wzdr/bin/wzdr`.
- **Le binaire du harnais et son dossier d’état dédié**, ainsi que les `[[sandbox.mount]]` et `[sandbox.env]` déclarés dans `<home>/config.toml`.

Votre dossier personnel, les dépôts des autres projets, `<home>/token`, `<home>/lead.token` et les sockets Unix de l’hôte (comme D-Bus ou des moteurs de conteneurs) sont absents.

```figure
security-graph
```

## Ce que le bac à sable laisse ouvert

Le bac à sable limite ce qu’une erreur d’agent peut endommager, **pas** un programme hostile déterminé disposant d’un accès réseau :

- **Le réseau est tout ou rien.** Un rôle a `host` ou `none`. Avec `host` (requis par les trois harnais réels), un agent atteint Internet et tout service écoutant sur la boucle locale de l’hôte (`127.0.0.1`).
- **L’identifiant dédié du harnais est dans le bac à sable.** Comme le CLI du harnais tourne dans le bac à sable, le shell de l’agent peut lire la connexion ou la clé dédiée de l’outil.
- **Dossier partagé des branches de cartes.** Les agents lisent les magasins d’objets des autres cartes actives et peuvent techniquement toucher aux références `card/*` voisines, même si la fusion ne prend que le commit validé vers `main`.
- **Commandes de vérification et hooks git.** La file de fusion exécute la commande de vérification du projet dans un bac à sable avec réseau ; les hooks git du dépôt s’exécutent dans le bac à sable de l’agent lors du commit.
- **Journaux d’exécution et liste des processus.** Les journaux (`<home>/runs`) conservent la sortie du harnais et ne sont lisibles que par `user` et `lead`. Sous Linux, les variables d’environnement (dont `WZDR_TOKEN`) passent par un descripteur de fichier et non en arguments de ligne de commande afin que les autres utilisateurs de l’hôte ne les voient pas dans `ps`.

## Où se trouvent les identifiants

| Identifiant | Emplacement | Qui peut le lire |
|---|---|---|
| **Jeton utilisateur** | `<home>/token` (`0600`), haché en SHA-256 dans SQLite | Uniquement `user` ; une page du navigateur ne le détient jamais : `wzdr open` connecte le navigateur par une session que ses onglets partagent ; l’application bureau le transmet via IPC Tauri. |
| **Jeton du lead** | `<home>/lead.token` (`0600`) | Passé au terminal du lead (`WZDR_TOKEN`) ; le lead tourne hors bac à sable sur l’hôte. |
| **Jeton d’exécution** | `WZDR_TOKEN` dans l’environnement du bac à sable | Émis à la prise en charge, limité à la carte de l’exécution et révoqué à sa fin. |
| **Connexions des harnais** | `<home>/harness/<id>/` | Dédiées à wzdr (`wzdr harness login <id>`) ; les révoquer laisse vos comptes personnels intacts. |

Les jetons d’agents reçoivent `403` sur les routes réservées à l’utilisateur et au lead (`/api/home`, `/api/logbook`, `/api/notes`, `/api/setup`, `/api/ops/*`, `/api/config` et les journaux d’exécution).

**Un lien vers un aperçu local ne peut pas prendre votre session.** Le navigateur remet le cookie du tableau à tout serveur de `127.0.0.1`, celui d’un agent compris ; ce cookie seul n’ouvre rien, car la page y joint une preuve que seule l’adresse du tableau peut lire. « Se déconnecter » ferme la session dans tous les onglets.

## Pour aller plus loin

- [Référence sécurité](../../security.md) — table complète des montages, construction de `bwrap`, réserves macOS et règles des liens Markdown.
- [Harnais](harnesses.md) — fichiers d’identifiants et isolation par harnais.
- [Liste de contrôle macOS](../../macos.md) — ce qu’il reste à vérifier sur macOS.
