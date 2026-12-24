//! `--help` in French. The `///` comments stay the English that clap derives; the French is this table,
//! keyed by the English sentence, and put on the command before it parses. A test holds the two
//! together: a sentence without its French, or a French nobody asks for, is red.

use clap::{Arg, ArgAction, Command};

/// `command` and everything under it, speaking French.
pub fn french(command: Command) -> Command {
    translated(command, true)
}

fn say(english: &str) -> String {
    let found = HELP.iter().find(|(en, _)| *en == english);
    found.map_or(english, |(_, fr)| fr).to_owned()
}

fn translated(mut command: Command, root: bool) -> Command {
    if let Some(about) = command.get_about().map(ToString::to_string) {
        command = command.about(say(&about)).long_about(None::<&str>);
    }
    command = command.mut_args(argument).disable_help_flag(true).arg(
        Arg::new("help").short('h').long("help").action(ArgAction::Help).help("Afficher l'aide"),
    );
    if root {
        command = command.disable_version_flag(true).arg(
            Arg::new("version")
                .short('V')
                .long("version")
                .action(ArgAction::Version)
                .help("Afficher la version"),
        );
    }
    let positionals = command.get_positionals().any(|arg| !arg.is_hide_set());
    let subcommands = command.get_subcommands().any(|sub| !sub.is_hide_set());
    let mut template = "{about-with-newline}\nUtilisation : {usage}\n".to_owned();
    if subcommands {
        template.push_str("\nCommandes :\n{subcommands}\n");
    }
    if positionals {
        template.push_str("\nArguments :\n{positionals}\n");
    }
    template.push_str("\nOptions :\n{options}");
    command
        .help_template(template)
        .subcommand_value_name("COMMANDE")
        .mut_subcommands(|sub| translated(sub, false))
}

/// The help of one argument, with what clap would have added to it in English.
fn argument(arg: Arg) -> Arg {
    let mut help = arg.get_help().map(|help| say(&help.to_string())).unwrap_or_default();
    let mut said = |more: String| {
        if !help.is_empty() {
            help.push(' ');
        }
        help.push_str(&more);
    };
    let takes_values = arg.get_action().takes_values();
    let defaults: Vec<_> = arg.get_default_values().iter().map(|v| v.to_string_lossy()).collect();
    if takes_values && !defaults.is_empty() {
        said(format!("[défaut : {}]", defaults.join(", ")));
    }
    let values = arg.get_possible_values();
    let values: Vec<&str> =
        values.iter().filter(|v| !v.is_hide_set()).map(|v| v.get_name()).collect();
    if takes_values && !values.is_empty() {
        said(format!("[valeurs possibles : {}]", values.join(", ")));
    }
    let arg = match takes_values {
        true => arg.hide_default_value(true).hide_possible_values(true),
        false => arg,
    };
    if help.is_empty() { arg } else { arg.help(help).long_help(None::<&str>) }
}

#[rustfmt::skip]
const HELP: &[(&str, &str)] = &[
    ("0 clears it", "0 l'efface"),
    ("A JSON file (`-`: standard input) holding the whole request: kind, text and form", "Un fichier JSON (`-` : l'entrée standard) qui contient toute la demande : genre, texte et formulaire"),
    ("A board of cards worked by headless agents: the server and its command line", "Un tableau de cartes traitées par des agents sans interface : le serveur et sa ligne de commande"),
    ("A card, its comments and why it moves or not", "Une carte, ses commentaires et pourquoi elle avance ou non"),
    ("A field's value, `<field>=<value>`; may be given again", "La valeur d'un champ, `<champ>=<valeur>` ; peut être répété"),
    ("A file of the card's work folder or worktree", "Un fichier du dossier de travail ou du worktree de la carte"),
    ("A kind (`card.moved`), or a family written with its dot (`run.`)", "Un genre (`card.moved`), ou une famille écrite avec son point (`run.`)"),
    ("A project's specification: read it, list its versions, save one (the user or the lead)", "Le cahier des charges d'un projet : le lire, lister ses versions, en enregistrer une (l'utilisateur ou le lead)"),
    ("A skill the role reads; given again, the list is replaced", "Une compétence que le rôle lit ; dès qu'elle est donnée, la liste est remplacée"),
    ("A word to its author; `-` reads standard input", "Un mot à son auteur ; `-` lit l'entrée standard"),
    ("Accept or dismiss a proposed card", "Accepter ou écarter une carte proposée"),
    ("Add a comment to a card", "Ajouter un commentaire à une carte"),
    ("Add a note; `-` reads standard input", "Ajouter une note ; `-` lit l'entrée standard"),
    ("Add a repository to a project (the user): the one of the current folder, or `--path`", "Ajouter un dépôt à un projet (l'utilisateur) : celui du dossier courant, ou `--path`"),
    ("All projects", "Tous les projets"),
    ("All roles", "Tous les rôles"),
    ("All settings", "Tous les réglages"),
    ("An empty name clears it", "Un nom vide l'efface"),
    ("An empty name leaves the choice to the harness", "Un nom vide laisse le choix au harnais"),
    ("Answer a request (the user)", "Répondre à une demande (l'utilisateur)"),
    ("Answer in advance which harness is the lead's", "Dire d'avance quel harnais est celui du lead"),
    ("Answer in advance which harnesses to log the tool's agents in on", "Dire d'avance sur quels harnais connecter les agents de l'outil"),
    ("Answer in advance which repository is the project", "Dire d'avance quel dépôt est le projet"),
    ("Ask the user for a gesture only a human can do", "Demander à l'utilisateur un geste que seul un humain peut faire"),
    ("Ask the user something, from a card", "Demander quelque chose à l'utilisateur, depuis une carte"),
    ("Assign a card to oneself and put it in progress", "S'attribuer une carte et la mettre en cours"),
    ("Bring an archived project back (the user)", "Ramener un projet archivé (l'utilisateur)"),
    ("Change a project (the user)", "Modifier un projet (l'utilisateur)"),
    ("Change a repository's branch or check command (the user)", "Changer la branche ou la commande de vérification d'un dépôt (l'utilisateur)"),
    ("Change a setting (the user)", "Changer un réglage (l'utilisateur)"),
    ("Change the fields of a card", "Modifier les champs d'une carte"),
    ("Check the sandbox, git and the harnesses of this machine", "Vérifier le bac à sable, git et les harnais de cette machine"),
    ("Copy the board into `<home>/backups`, whether a server runs or not", "Copier le tableau dans `<home>/backups`, qu'un serveur tourne ou non"),
    ("Create a card", "Créer une carte"),
    ("Create a role, or change what is given of one", "Créer un rôle, ou changer ce qui est donné d'un rôle"),
    ("Days back from now: 1, 7 or 30 (default: 7)", "Nombre de jours en arrière : 1, 7 ou 30 (défaut : 7)"),
    ("Days back from now: 7, 30 or 90 (default: 30)", "Nombre de jours en arrière : 7, 30 ou 90 (défaut : 30)"),
    ("Discard a note", "Jeter une note"),
    ("Each harness: what it can do, the roles that run on it, its quota windows", "Chaque harnais : ce qu'il sait faire, les rôles qui tournent dessus, ses fenêtres de quota"),
    ("Freeze the asking card until the user has done it", "Geler la carte qui demande jusqu'à ce que l'utilisateur l'ait fait"),
    ("Freeze the card until the answer", "Geler la carte jusqu'à la réponse"),
    ("Give a card another try", "Redonner un essai à une carte"),
    ("Give a verdict on a card in review", "Rendre un verdict sur une carte en relecture"),
    ("Give up after this many seconds (default: 1800, at most 3600)", "Abandonner après ce nombre de secondes (défaut : 1800, au plus 3600)"),
    ("Hand a file over as a deliverable of a card", "Remettre un fichier comme livrable d'une carte"),
    ("Hold a card until something happens", "Retenir une carte jusqu'à ce que quelque chose arrive"),
    ("How long the cards and the waits take over a period", "Combien de temps prennent les cartes et les attentes sur une période"),
    ("How many events at most (default: 100)", "Combien d'événements au plus (défaut : 100)"),
    ("How many lines (default: 200)", "Combien de lignes (défaut : 200)"),
    ("How many of it may run at once", "Combien peuvent tourner à la fois"),
    ("Launch a role no more", "Ne plus lancer un rôle"),
    ("Leave the terminal and return once the server answers", "Quitter le terminal et revenir dès que le serveur répond"),
    ("Let a role be launched again", "Permettre à nouveau de lancer un rôle"),
    ("Lift the suspension of a harness (the user)", "Lever la suspension d'un harnais (l'utilisateur)"),
    ("List the versions, newest first, with no text", "Lister les versions, la plus récente d'abord, sans le texte"),
    ("Log the tool's agents in, with the harness's own login", "Connecter les agents de l'outil, avec la connexion propre au harnais"),
    ("Make a card of the backlog of a note", "Faire d'une note une carte du backlog"),
    ("Mark what is printed as told", "Marquer comme dit ce qui est affiché"),
    ("Move a card to a column; moving to `done` validates it", "Déplacer une carte vers une colonne ; la mettre en `done` la valide"),
    ("One answer to choose from; a decision has 2 to 5; not with `--source`", "Une réponse au choix ; une décision en a 2 à 5 ; pas avec `--source`"),
    ("One card: read it, write it, act on it", "Une carte : la lire, l'écrire, agir dessus"),
    ("One line, shown on the project's lane; an empty one clears it (the user or the lead)", "Une ligne, affichée sur la bande du projet ; vide, elle l'efface (l'utilisateur ou le lead)"),
    ("One project", "Un projet"),
    ("One role", "Un rôle"),
    ("One run", "Une exécution"),
    ("One run: read it, stop it, write to it", "Une exécution : le lire, l'arrêter, lui écrire"),
    ("One setting", "Un réglage"),
    ("Only the cards of this project", "Seulement les cartes de ce projet"),
    ("Only the cards the user holds: assigned to them, or for them to review", "Seulement les cartes de l'utilisateur : celles qui lui sont attribuées ou qu'il doit relire"),
    ("Only the events before this one (its number): the page before", "Seulement les événements avant celui-ci (son numéro) : la page d'avant"),
    ("Only the events of this actor (`user`, `lead`, `system`, `worker-1`…)", "Seulement les événements de cet acteur (`user`, `lead`, `system`, `worker-1`…)"),
    ("Only the events of this card", "Seulement les événements de cette carte"),
    ("Only the events of this project (its slug)", "Seulement les événements de ce projet (son slug)"),
    ("Only those still running", "Seulement celles qui tournent encore"),
    ("Only those still waiting", "Seulement celles qui attendent encore"),
    ("Port on 127.0.0.1 (default: the one of `config.toml`; 0: any free one)", "Port sur 127.0.0.1 (défaut : celui de `config.toml` ; 0 : un port libre au choix)"),
    ("Print the API's JSON, one document and nothing else", "Afficher le JSON de l'API, un seul document et rien d'autre"),
    ("Print the six steps and exit 1 when the installation is not complete; starts no server", "Afficher les six étapes et sortir en 1 si l'installation est incomplète ; ne démarre aucun serveur"),
    ("Open the board in the browser, signed in: no token in any address", "Ouvrir le tableau dans le navigateur, déjà connecté : aucun jeton dans une adresse"),
    ("Print the user's token", "Afficher le jeton de l'utilisateur"),
    ("Put a backup in the board's place; the board it replaces is kept", "Mettre une sauvegarde à la place du tableau ; le tableau remplacé est gardé"),
    ("Read a request as its page does", "Lire une demande comme le fait sa page"),
    ("Read this version instead of the current one", "Lire cette version au lieu de la version courante"),
    ("Register the repository of the current folder as a project", "Enregistrer le dépôt du dossier courant comme projet"),
    ("Remove a repository, while no card names it (the user)", "Retirer un dépôt, tant qu'aucune carte ne le nomme (l'utilisateur)"),
    ("Run at the start of each turn of the lead: hands over what the board has to say", "Lancé au début de chaque tour du lead : lui remet ce que le tableau a à dire"),
    ("Run the lead's session in this terminal: the harness the server names, in the project's folder", "Lancer la session du lead dans ce terminal : le harnais que le serveur nomme, dans le dossier du projet"),
    ("Run the server of the board", "Lancer le serveur du tableau"),
    ("Run when the lead is about to end its turn: reads the hook's JSON on standard input", "Lancé quand le lead va finir son tour : lit le JSON du hook sur l'entrée standard"),
    ("Save the text of this file (`-`: standard input) as a new version", "Enregistrer le texte de ce fichier (`-` : l'entrée standard) comme nouvelle version"),
    ("Save the text of version N again, on top of the current version", "Enregistrer à nouveau le texte de la version N, par-dessus la version courante"),
    ("Say that a project builds on another (the user or the lead)", "Dire qu'un projet s'appuie sur un autre (l'utilisateur ou le lead)"),
    ("Say that a project no longer builds on another (the user or the lead)", "Dire qu'un projet ne s'appuie plus sur un autre (l'utilisateur ou le lead)"),
    ("Say what was done with an answer", "Dire ce qui a été fait d'une réponse"),
    ("Set a project apart, when none of its cards is open (the user)", "Mettre un projet à l'écart, quand aucune de ses cartes n'est ouverte (l'utilisateur)"),
    ("Stop a run", "Arrêter une exécution"),
    ("Stop the server", "Arrêter le serveur"),
    ("Suggest a card, for the lead or the user to accept", "Proposer une carte, que le lead ou l'utilisateur accepte"),
    ("Take a card off the board", "Retirer une carte du tableau"),
    ("Take a request back", "Retirer une demande"),
    ("Take every default without asking (a login is run only for the harnesses `--agents` names)", "Prendre chaque valeur par défaut sans demander (une connexion n'est lancée que pour les harnais que `--agents` nomme)"),
    ("Thaw a card by hand", "Dégeler une carte à la main"),
    ("Thaw once this card is merged; may be given again", "Dégeler quand cette carte est fusionnée ; peut être répété"),
    ("Thaw once this request is answered", "Dégeler quand cette demande a sa réponse"),
    ("The asking card's number", "Le numéro de la carte qui demande"),
    ("The branch the merge queue moves", "La branche que la file de fusion fait avancer"),
    ("The branch the merge queue moves (default: `main`)", "La branche que la file de fusion fait avancer (défaut : `main`)"),
    ("The card this one is a part of", "La carte dont celle-ci est une partie"),
    ("The card's number", "Le numéro de la carte"),
    ("The card's title (default: the note's first line)", "Le titre de la carte (défaut : la première ligne de la note)"),
    ("The cards, column by column", "Les cartes, colonne par colonne"),
    ("The check command run before a merge in this repository", "La commande de vérification lancée avant une fusion dans ce dépôt"),
    ("The check command; an empty one clears it", "La commande de vérification ; vide, elle l'efface"),
    ("`local` or `pull_request`: how validated cards reach the main branch (the user)", "`local` ou `pull_request` : comment les cartes validées arrivent sur la branche principale (l'utilisateur)"),
    ("The closed ones too", "Aussi celles qui sont fermées"),
    ("The column it is born in (default: `backlog`)", "La colonne où elle naît (défaut : `backlog`)"),
    ("The command that checks the project before a merge", "La commande qui vérifie le projet avant une fusion"),
    ("The comments of a card, oldest first", "Les commentaires d'une carte, le plus ancien d'abord"),
    ("The dialect of the harness that calls it", "Le dialecte du harnais qui l'appelle"),
    ("The file to put in the board's place: one of `<home>/backups`", "Le fichier à mettre à la place du tableau : un de `<home>/backups`"),
    ("The harness that runs it; needed for a new one", "Le harnais qui le fait tourner ; obligatoire pour un nouveau rôle"),
    ("The harness's name", "Le nom du harnais"),
    ("The harnesses that run agents", "Les harnais qui font tourner les agents"),
    ("The harnesses the server knows, and their state", "Les harnais que le serveur connaît, et leur état"),
    ("The hooks of the lead's harness", "Les hooks du harnais du lead"),
    ("The id of the chosen option, `none`, or the verdict: passed, failed, approved, changes", "L'identifiant de l'option choisie, `none`, ou le verdict : passed, failed, approved, changes"),
    ("The last lines of a run's log", "Les dernières lignes du journal d'une exécution"),
    ("The note's number", "Le numéro de la note"),
    ("The open notes, newest first", "Les notes ouvertes, la plus récente d'abord"),
    ("The operations pages: harnesses, incidents, consumption, performance, the diagnostic", "Les pages d'exploitation : harnais, incidents, consommation, performance, diagnostic"),
    ("The option the asker recommends, by its place counted from 1; a decision needs it", "L'option que recommande le demandeur, par son rang à partir de 1 ; obligatoire pour une décision"),
    ("The project (default: the one of the current folder, or the only one)", "Le projet (défaut : celui du dossier courant, ou le seul)"),
    ("The project's name (default: the folder's)", "Le nom du projet (défaut : celui du dossier)"),
    ("The project's slug", "Le slug du projet"),
    ("The projects", "Les projets"),
    ("The question, or `-` to read it from standard input; not with `--source`", "La question, ou `-` pour la lire sur l'entrée standard ; pas avec `--source`"),
    ("The repositories more of a project", "Les dépôts supplémentaires d'un projet"),
    ("The repositories more of a project, for an app made of several services", "Les dépôts supplémentaires d'un projet, pour une application faite de plusieurs services"),
    ("The repository more of the project it is on (default: its parent's, else the one of the current folder, else the project's own); an empty name is the project's own", "Le dépôt supplémentaire du projet où elle se trouve (défaut : celui de sa carte parente, sinon celui du dossier courant, sinon celui du projet) ; un nom vide désigne celui du projet"),
    ("The repository more of the project, before the card has run; an empty name is the project's own", "Le dépôt supplémentaire du projet, avant que la carte ait tourné ; un nom vide désigne celui du projet"),
    ("The request's number", "Le numéro de la demande"),
    ("The requests, oldest first", "Les demandes, la plus ancienne d'abord"),
    ("The roles agents play", "Les rôles que jouent les agents"),
    ("The run's number", "Le numéro de l'exécution"),
    ("The runs and the marks of the last hours", "Les exécutions et les repères des dernières heures"),
    ("The runs, newest first", "Les exécutions, la plus récente d'abord"),
    ("The section of the first message a run of this role reads under « Skills » (asks the server for the role)", "La section du premier message qu'une exécution de ce rôle lit sous « Skills » (demande le rôle au serveur)"),
    ("The server to talk to (default: `WZDR_URL`, else the local one)", "Le serveur à qui parler (défaut : `WZDR_URL`, sinon le serveur local)"),
    ("The server's health and what the dispatcher sees", "La santé du serveur et ce que voit le dispatcher"),
    ("The server's own checks; exits 1 when one is failing", "Les vérifications du serveur ; sort en 1 si l'une échoue"),
    ("Set up the installation step by step (or check it with `--status`)", "Configurer l'installation étape par étape (ou la vérifier avec `--status`)"),
    ("The text, or `-` to read it from standard input", "Le texte, ou `-` pour le lire sur l'entrée standard"),
    ("The time line: the journal's events, the newest last", "Le fil du temps : les événements du journal, le plus récent en dernier"),
    ("The user's notepad", "Le bloc-notes de l'utilisateur"),
    ("The version the text was written from: a stale one is refused", "La version d'où le texte a été écrit : une version périmée est refusée"),
    ("The window, in hours: 12, 24 or 72 (default 24)", "La fenêtre, en heures : 12, 24 ou 72 (défaut : 24)"),
    ("Tokens and cost of the runs of a period", "Jetons et coût des exécutions d'une période"),
    ("Wait until the lead has something to know", "Attendre que le lead ait quelque chose à apprendre"),
    ("What a card says after `--repo` (default: the folder's name)", "Ce qu'une carte dit après `--repo` (défaut : le nom du dossier)"),
    ("What changed, one line", "Ce qui a changé, en une ligne"),
    ("What is to be done; `-` reads standard input", "Ce qu'il faut faire ; `-` lit l'entrée standard"),
    ("What is waited for; not with `--source`", "Ce qui est attendu ; pas avec `--source`"),
    ("What is wrong now, and the runs that failed in the last seven days", "Ce qui ne va pas maintenant, et les exécutions qui ont échoué ces sept derniers jours"),
    ("What somebody waits for from the user", "Ce que quelqu'un attend de l'utilisateur"),
    ("What the board does", "Ce que fait le tableau"),
    ("What the file is", "Ce qu'est le fichier"),
    ("What the lead has not been told yet", "Ce qui n'a pas encore été dit au lead"),
    ("What the lead's harness calls", "Ce que le harnais du lead appelle"),
    ("What the role is for; needed for a new one", "À quoi sert le rôle ; obligatoire pour un nouveau rôle"),
    ("What the role is told about itself; `-` reads standard input", "Ce qu'on dit au rôle sur lui-même ; `-` lit l'entrée standard"),
    ("What the sessions of the tool are told to read", "Ce que les sessions de l'outil doivent lire"),
    ("What the user does, in a line", "Ce que fait l'utilisateur, en une ligne"),
    ("What waits for the user, as the home page lists it", "Ce qui attend l'utilisateur, comme la page d'accueil le liste"),
    ("What was checked, or what to change; `-` reads standard input", "Ce qui a été vérifié, ou ce qu'il faut changer ; `-` lit l'entrée standard"),
    ("What was done; `-` reads standard input", "Ce qui a été fait ; `-` lit l'entrée standard"),
    ("What was seen, and where; `-` reads standard input", "Ce qui a été vu, et où ; `-` lit l'entrée standard"),
    ("Where it belongs: `<domain>/<element>`", "Où le ranger : `<domaine>/<élément>`"),
    ("Who reviews it: a role, `user` or `lead`", "Qui la relit : un rôle, `user` ou `lead`"),
    ("Who works on it: a role, `user` or `lead`", "Qui y travaille : un rôle, `user` ou `lead`"),
    ("Why a card moves or does not", "Pourquoi une carte avance ou non"),
    ("Why it waits; `-` reads standard input", "Pourquoi elle attend ; `-` lit l'entrée standard"),
    ("Why, the exact commands, what can go wrong and how to undo; `-` reads standard input", "Pourquoi, les commandes exactes, ce qui peut mal tourner et comment revenir en arrière ; `-` lit l'entrée standard"),
    ("Words of one's own; `-` reads standard input", "Quelques mots à soi ; `-` lit l'entrée standard"),
    ("Write to a running agent, and keep the words on its card", "Écrire à un agent au travail, et garder les mots sur sa carte"),
    ("`-` reads standard input", "`-` lit l'entrée standard"),
    ("`scoping`, `active` or `done` (the lead may move between the first two)", "`scoping`, `active` ou `done` (le lead peut passer de l'un à l'autre des deux premiers)"),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use clap::CommandFactory as _;

    use super::*;

    /// Every English sentence of the help a person can read.
    fn sentences(command: &Command, found: &mut BTreeSet<String>) {
        found.extend(command.get_about().map(ToString::to_string));
        found.extend(
            command
                .get_arguments()
                .filter(|arg| !arg.is_hide_set())
                .filter_map(|arg| arg.get_help().map(ToString::to_string)),
        );
        for sub in command.get_subcommands().filter(|sub| !sub.is_hide_set()) {
            sentences(sub, found);
        }
    }

    #[test]
    fn every_sentence_of_the_help_has_its_french_and_no_french_is_left_over() {
        let mut found = BTreeSet::new();
        sentences(&crate::Cli::command(), &mut found);
        let known: BTreeSet<String> = HELP.iter().map(|(en, _)| (*en).to_owned()).collect();
        let missing: Vec<&String> = found.difference(&known).collect();
        assert!(missing.is_empty(), "no French for: {missing:#?}");
        let left: Vec<&String> = known.difference(&found).collect();
        assert!(left.is_empty(), "French for a sentence the help no longer says: {left:#?}");
        assert_eq!(HELP.len(), known.len(), "a sentence is written twice");
    }

    #[test]
    fn the_translated_command_is_one_clap_accepts() {
        french(crate::Cli::command()).debug_assert();
    }
}
