# Wizarderie

Un environnement de développement agentique open source : une session interactive (**le lead**) coordonne des agents headless en bac à sable à travers un tableau de cartes, chacun dans son propre worktree Git.

*Read in English: [README.md](README.md)*

![Tableau Wizarderie](docs/images/board.png)

## Pourquoi l'essayer

- **Sûr par construction :** chaque agent tourne dans son worktree Git et son bac à sable (`bubblewrap` sous Linux) ; une file de fusion rebase, lance votre vérification et reste le seul chemin vers votre branche principale.
- **Un lead, plusieurs harnais :** fonctionne avec Claude Code, Hermes et Antigravity (`agy`), avec possibilité d'exiger la relecture par un autre harnais que celui de l'auteur.
- **Local et humain dans la boucle :** un seul binaire `wzdr` sur `127.0.0.1`, une application desktop Tauri 2 avec terminal intégré, interface en français et en anglais, et une page d'accueil qui remonte ce qui vous attend.

## Essayer en trois commandes

Il vous faut Rust via `rustup`, Node 24 ou plus récent, git et, sous Linux, [bubblewrap](https://github.com/containers/bubblewrap) (`bwrap`). Depuis un clone du dépôt (~3 min 30 pour la première compilation) :

```sh
make build                                   # l'interface, puis le binaire (~3 min 30 à froid)
cargo install --path crates/wzdr --locked    # `wzdr` dans votre PATH
wzdr setup                                   # l'assistant : lancez-le dans un de vos dépôts
```

**L'application de bureau** (la même page, avec le terminal du lead) n'a pas encore d'installeur : depuis le clone, `make app` la construit et installe `wzdr` et `wzdr-app` côte à côte ; lancez ensuite `wzdr-app`. Sous Linux il lui faut les bibliothèques système de Tauri ([`CONTRIBUTING.md`](CONTRIBUTING.md)).

## Documentation en français

- **Toute la documentation en pages web, hors ligne :** [`docs/html/index.html`](docs/html/index.html), à ouvrir depuis votre clone.
- **Guide complet :** [`docs/guide/fr/index.md`](docs/guide/fr/index.md) (également disponible dans l'onglet « Docs » de l'application).
- **Détail des commandes, architecture et état des lieux :** [`README.md`](README.md) (en anglais) et [`docs/README.md`](docs/README.md).
- **Points non encore vérifiés :** macOS est expérimental ([`docs/macos.md`](docs/macos.md)) ; la pull request bout en bout sur une vraie forge et le réveil automatique du lead sans frappe clavier n'ont pas encore été vérifiés avec un humain.

Licence : Apache-2.0 ([`LICENSE`](LICENSE)).
