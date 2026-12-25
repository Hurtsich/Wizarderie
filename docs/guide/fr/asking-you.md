# Quand il a besoin de vous

Un agent qui a besoin d’un humain ne devine pas : il demande, et la question attend sur la page **Accueil**.

```figure
asking-schema
```

## Les demandes

Une **demande** est une question avec un formulaire : une décision (`decision`, 2 à 5 options, une recommandée), un essai (`trial`, des étapes à suivre) ou une validation (`validation`, quelque chose à regarder). Vous seul y répondez. Avec un gel, la carte attend et repart à votre réponse.

```sh
wzdr request ask 1 "Which greeting?" --kind decision \
  --option "Hello" --option "Hi" --recommend 1 --freeze
wzdr request list --open
wzdr request answer 1 --choice o1
wzdr request applied 1 -m "done"
```

Pour `none`, `failed` ou `changes`, ajoutez vos mots avec `-m`. Ensuite la réponse reste « à appliquer » jusqu’à ce que quelqu’un dise ce qui en a été fait.

```figure
asking-graph
```

## Les gestes

Un **geste** est ce que seul un humain peut faire : installer un paquet, se connecter, brancher un appareil. C’est une carte confiée à `user`, dans « À faire » (`todo`). Passez-la en « Fait » (`done`) quand c’est fait : il n’y a rien à fusionner, et la carte gelée sur lui repart.

```sh
wzdr gesture 1 "Install the library" -d "sudo apt install libfoo-dev" --freeze
wzdr board --mine
```

```figure
gesture-graph
```

## Mentions et notes

Un commentaire peut nommer `@user` ou `@lead` ; rien d’autre n’est une mention. Une mention de vous attend sur l’accueil jusqu’à ce que vous ouvriez la carte. Une **note** est une ligne pour vous et le lead ; elle peut devenir une carte du « Backlog ».

```sh
wzdr card comment 1 "@user the logo is ready to look at"
wzdr note add "Think about a dark logo"
```

## L’accueil

Il liste ce qui vous attend : demandes, cartes à valider et à relire, gestes, cartes à relancer et mentions non lues — le nombre à côté d’**Accueil** les compte. Les cartes que le lead peut valider sont à part tant qu’une session de lead est présente. Il montre aussi les réponses données, vos notes, les exécutions en cours et le **journal de bord** des 12, 24 ou 72 dernières heures.

```sh
wzdr awaiting
wzdr logbook --hours 72
```

## À lire ensuite

- [Les écrans](screens.md) — les pages où répondre.
- [Les exécutions](runs.md) — le gel.
