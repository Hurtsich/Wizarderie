//! The refusals of the API in French: a catalogue of sentence patterns, English then French.
//!
//! The rules write their refusals in English, once, where they decide. A reader who asked for French
//! (the page, or the command line with `WZDR_LANG=fr`) gets the same refusal from this table: the English
//! sentence is matched against a pattern, the values between braces are taken out of it, and the French
//! pattern is filled with them. A sentence no pattern matches stays English — the reader still gets the
//! refusal, never a blank. Agents ask for no language and read English.

/// `(english, french)`: `{name}` stands for a value, the same names on both sides.
const PATTERNS: &[(&str, &str)] = &[
    // Who may do what.
    (
        "an agent may {what} on its own card only: ask the user or the lead for card {id}",
        "un agent peut {what} sur sa propre carte seulement : demandez à l'utilisateur ou au lead pour la carte {id}",
    ),
    (
        "an agent only proposes cards: create a proposal, which goes to the backlog",
        "un agent ne fait que proposer des cartes : créez une proposition, elle va au backlog",
    ),
    (
        "only the user, the lead or an agent create cards",
        "seuls l'utilisateur, le lead ou un agent créent des cartes",
    ),
    (
        "a card is not created `done`: create it elsewhere, then validate it",
        "une carte n'est pas créée `done` : créez-la ailleurs, puis validez-la",
    ),
    (
        "only the user reopens a card that is `done`",
        "seul l'utilisateur rouvre une carte qui est `done`",
    ),
    (
        "card {id} is not handed over, its worktree holds uncommitted changes:\n{files}\nCommit what belongs to the card, delete what does not (caches, build outputs), or add it to `.gitignore` and commit that; then run `wzdr card move {again} review` again",
        "la carte {id} n'est pas remise, son worktree contient des changements non commités :\n{files}\nCommitez ce qui appartient à la carte, supprimez le reste (caches, fichiers de construction), ou ajoutez-le à `.gitignore` et commitez-le ; puis relancez `wzdr card move {again} review`",
    ),
    (
        "an agent only moves its own card from `in_progress` to `review`, from a work run",
        "un agent ne déplace que sa propre carte, de `in_progress` à `review`, depuis une exécution de travail",
    ),
    (
        "an agent only gives a verdict from a review run, on that run's card",
        "un agent ne donne un verdict que depuis une exécution de relecture, sur la carte de cette exécution",
    ),
    (
        "nobody reviews their own work: leave the verdict to somebody else",
        "personne ne relit son propre travail : laissez le verdict à quelqu'un d'autre",
    ),
    (
        "the setting `review.cross_harness` is `require`: a review role of another harness reviews this card",
        "le réglage `review.cross_harness` est `require` : un rôle de relecture d'un autre harnais relit cette carte",
    ),
    (
        "only the user archives a card that is `done`",
        "seul l'utilisateur archive une carte qui est `done`",
    ),
    (
        "project `{slug}` is archived: bring it back with `wzdr project unarchive {again}`",
        "le projet `{slug}` est archivé : rétablissez-le avec `wzdr project unarchive {again}`",
    ),
    (
        "only the user changes a project's name, branch or check command",
        "seul l'utilisateur change le nom, la branche ou la commande de vérification d'un projet",
    ),
    (
        "only the user changes how a project's cards are merged",
        "seul l'utilisateur change la façon dont les cartes d'un projet sont fusionnées",
    ),
    (
        "project `{slug}` has {count} card(s) waiting for a pull request: merge or close them first",
        "le projet `{slug}` a {count} carte(s) en attente d'une pull request : fusionnez-les ou fermez-les d'abord",
    ),
    (
        "only the user moves a project to `done`, or out of it",
        "seul l'utilisateur passe un projet à `done`, ou l'en sort",
    ),
    (
        "only the user or the lead may change a project",
        "seuls l'utilisateur ou le lead peuvent modifier un projet",
    ),
    (
        "a project's description is one line: remove the line breaks",
        "la description d'un projet tient sur une ligne : retirez les retours à la ligne",
    ),
    (
        "a project's description holds at most {max} characters: shorten it",
        "la description d'un projet : {max} caractères au plus ; raccourcissez-la",
    ),
    (
        "project `{slug}` still has {count} open card(s): archive them or finish them first",
        "le projet `{slug}` a encore {count} carte(s) ouverte(s) : archivez-les ou terminez-les d'abord",
    ),
    ("project `{slug}` is not archived", "le projet `{slug}` n'est pas archivé"),
    (
        "project `{slug}` is archived: bring it back before linking it",
        "le projet `{slug}` est archivé : rétablissez-le avant de le lier",
    ),
    ("a project cannot build on itself", "un projet ne peut pas s'appuyer sur lui-même"),
    ("project `{from}` already builds on `{to}`", "le projet `{from}` s'appuie déjà sur `{to}`"),
    (
        "project `{to}` already builds on `{from}`, directly or through others: a link would make a cycle",
        "le projet `{to}` s'appuie déjà sur `{from}`, directement ou par d'autres : un lien ferait un cycle",
    ),
    (
        "a project builds on at most {max} projects: unlink one first",
        "un projet s'appuie sur {max} projets au plus : déliez-en un d'abord",
    ),
    (
        "only the user or the lead may link projects",
        "seuls l'utilisateur ou le lead peuvent lier des projets",
    ),
    (
        "only the user or the lead may unlink projects",
        "seuls l'utilisateur ou le lead peuvent délier des projets",
    ),
    (
        "`{path}` is already the repository of project `{slug}`: a repository is one project's",
        "`{path}` est déjà le dépôt du projet `{slug}` : un dépôt n'est qu'à un projet",
    ),
    (
        "`{path}` is already the repository of project `{slug}`: a repository is one project's; bring it back with `wzdr project unarchive {again}`",
        "`{path}` est déjà le dépôt du projet `{slug}` : un dépôt n'est qu'à un projet ; rétablissez-le avec `wzdr project unarchive {again}`",
    ),
    (
        "`{name}` is not a repository's name: use a-z, 0-9 and `-`, at most {max} characters",
        "`{name}` n'est pas un nom de dépôt : utilisez a-z, 0-9 et `-`, {max} caractères au plus",
    ),
    (
        "a project already has the slug `{slug}`: use another one",
        "un projet a déjà le nom court `{slug}` : choisissez un autre nom",
    ),
    (
        "project `{slug}` already has a repository named `{name}`: use another name",
        "le projet `{slug}` a déjà un dépôt nommé `{name}` : choisissez un autre nom",
    ),
    (
        "a project holds at most {max} repositories more: remove one first",
        "un projet a {max} dépôts de plus au plus : retirez-en un d'abord",
    ),
    (
        "`{path}` is already a repository of project `{slug}`: a repository is one project's",
        "`{path}` est déjà un dépôt du projet `{slug}` : un dépôt n'est qu'à un projet",
    ),
    (
        "`{path}` is already a repository of project `{slug}`: a repository is one project's; bring it back with `wzdr project unarchive {again}`",
        "`{path}` est déjà un dépôt du projet `{slug}` : un dépôt n'est qu'à un projet ; rétablissez-le avec `wzdr project unarchive {again}`",
    ),
    (
        "project `{slug}` has no repository `{name}`; it has: {names}",
        "le projet `{slug}` n'a pas de dépôt `{name}` ; il a : {names}",
    ),
    (
        "project `{slug}` has no repository more `{name}`",
        "le projet `{slug}` n'a pas de dépôt supplémentaire `{name}`",
    ),
    (
        "repository `{name}` of project `{slug}` is the repository of {count} card(s): they keep their history there",
        "le dépôt `{name}` du projet `{slug}` est celui de {count} carte(s) : elles y gardent leur historique",
    ),
    (
        "card {id} has already run in `{name}`: its branch is there. Make a card in the other repository",
        "la carte {id} a déjà tourné dans `{name}` : sa branche y est. Faites une carte dans l'autre dépôt",
    ),
    (
        "card {id} has already run in the project's own repository: its branch is there. Make a card in the other repository",
        "la carte {id} a déjà tourné dans le dépôt propre du projet : sa branche y est. Faites une carte dans l'autre dépôt",
    ),
    (
        "only the user or the lead may save a specification",
        "seuls l'utilisateur ou le lead peuvent enregistrer un cahier des charges",
    ),
    (
        "the specification changed since version {from} (it is at version {to}): read it again, carry your edit over, save again",
        "le cahier des charges a changé depuis la version {from} (il est à la version {to}) : relisez-le, reportez votre modification, enregistrez à nouveau",
    ),
    (
        "a version's note is one line: remove the line breaks",
        "la note d'une version tient sur une ligne : retirez les retours à la ligne",
    ),
    (
        "there is no version {version} of the specification of project `{slug}`",
        "il n'y a pas de version {version} du cahier des charges du projet `{slug}`",
    ),
    ("only the user answers a request", "seul l'utilisateur répond à une demande"),
    ("only the user reads the mentions", "seul l'utilisateur lit les mentions"),
    ("a note is not empty: write something", "une note n'est pas vide : écrivez quelque chose"),
    (
        "note {id} is closed: it became a card or was discarded",
        "la note {id} est close : elle est devenue une carte ou a été écartée",
    ),
    ("there is no note {id}", "il n'y a pas de note {id}"),
    (
        "`hours` is 12, 24 or 72: the logbook has three windows",
        "`hours` vaut 12, 24 ou 72 : le journal de bord a trois fenêtres",
    ),
    (
        "`tail` and `after` are two ways to read the journal: give one",
        "`tail` et `after` sont deux façons de lire le journal : donnez-en une",
    ),
    (
        "an agent only withdraws the request its run asked",
        "un agent ne retire que la demande posée par son exécution",
    ),
    (
        "only the user changes the board's configuration",
        "seul l'utilisateur change la configuration du tableau",
    ),
    ("only the lead may perform this action", "seul le lead peut faire cette action"),
    ("only the user or the lead may read this", "seuls l'utilisateur ou le lead peuvent lire ceci"),
    ("only the user or the lead may {what}", "seuls l'utilisateur ou le lead peuvent {what}"),
    // Delegation and validation.
    ("delegation is off: the user validates", "la délégation est coupée : l'utilisateur valide"),
    (
        "the lead worked on or approved card {id}: the user validates it",
        "le lead a travaillé sur la carte {id} ou l'a approuvée : l'utilisateur la valide",
    ),
    (
        "card {id} is not approved in `review`: have it reviewed",
        "la carte {id} n'est pas approuvée dans `review` : faites-la relire",
    ),
    (
        "the approval of card {id} is not independent: the user validates it, or a review role of another harness reviews it again",
        "l'approbation de la carte {id} n'est pas indépendante : l'utilisateur la valide, ou un rôle de relecture d'un autre harnais la relit",
    ),
    (
        "the branch of card {id} moved since its approval: it needs its review again",
        "la branche de la carte {id} a bougé depuis son approbation : elle doit être relue",
    ),
    (
        "card {id} has open sub-cards ({list}): close or archive them first",
        "la carte {id} a des sous-cartes ouvertes ({list}) : fermez-les ou archivez-les d'abord",
    ),
    (
        "card {id} has open sub-cards: close or archive them first",
        "la carte {id} a des sous-cartes ouvertes : fermez-les ou archivez-les d'abord",
    ),
    // The state of a card.
    (
        "card {id} is archived: nothing on it changes any more",
        "la carte {id} est archivée : plus rien n'y change",
    ),
    ("card {id} is frozen: thaw it first", "la carte {id} est gelée : dégelez-la d'abord"),
    (
        "card {id} is not frozen: there is nothing to thaw",
        "la carte {id} n'est pas gelée : il n'y a rien à dégeler",
    ),
    (
        "a run is active on card {id}: wait for its end or stop it",
        "une exécution est active sur la carte {id} : attendez sa fin ou arrêtez-la",
    ),
    (
        "a run is active on card {id}: stop it first",
        "une exécution est active sur la carte {id} : arrêtez-la d'abord",
    ),
    ("card {id} is `done`: reopen it first", "la carte {id} est `done` : rouvrez-la d'abord"),
    (
        "card {id} is not in `review`: move it there first",
        "la carte {id} n'est pas dans `review` : mettez-l'y d'abord",
    ),
    (
        "card {id} is already approved: it is reviewed again when it enters `review` again",
        "la carte {id} est déjà approuvée : elle est relue quand elle rentre de nouveau dans `review`",
    ),
    ("card {id} is not an open proposal", "la carte {id} n'est pas une proposition ouverte"),
    (
        "card {id} is not in the column of this kind of run",
        "la carte {id} n'est pas dans la colonne de ce genre d'exécution",
    ),
    ("card {id} is already approved", "la carte {id} est déjà approuvée"),
    ("card {id} is already merged", "la carte {id} est déjà fusionnée"),
    (
        "what this freeze waits for has already happened: do not freeze",
        "ce que ce gel attend est déjà arrivé : ne gelez pas",
    ),
    // What is asked.
    (
        "a comment is not empty: write something",
        "un commentaire n'est pas vide : écrivez quelque chose",
    ),
    (
        "`changes` needs a comment: say what to change",
        "`changes` demande un commentaire : dites quoi changer",
    ),
    (
        "a freeze needs a reason: say what the card waits for",
        "un gel demande une raison : dites ce que la carte attend",
    ),
    (
        "a request needs a text: say what you ask",
        "une demande demande un texte : dites ce que vous demandez",
    ),
    (
        "request {id} needs a `choice`: give one of {list}",
        "la demande {id} demande un `choice` : donnez l'un de {list}",
    ),
    (
        "`{choice}` is not a choice of request {id}: give one of {list}",
        "`{choice}` n'est pas un choix de la demande {id} : donnez l'un de {list}",
    ),
    (
        "the choice `{choice}` needs a `text`: say what you want instead, what you saw or what to change",
        "le choix `{choice}` demande un `text` : dites ce que vous voulez à la place, ce que vous avez vu ou quoi changer",
    ),
    (
        "`{key}` is not a field of request {id}: answer the fields it has",
        "`{key}` n'est pas un champ de la demande {id} : répondez aux champs qu'elle a",
    ),
    ("the field `{key}` takes a text", "le champ `{key}` prend un texte"),
    ("the field `{key}` takes a number", "le champ `{key}` prend un nombre"),
    ("the field `{key}` takes true or false", "le champ `{key}` prend vrai ou faux"),
    ("the field `{key}` takes one of {list}", "le champ `{key}` prend l'un de {list}"),
    (
        "the field `{key}` is required: give it a value, or choose `none`",
        "le champ `{key}` est obligatoire : donnez-lui une valeur, ou choisissez `none`",
    ),
    (
        "only the user, the lead or an agent of the request's card marks an answer applied",
        "seuls l'utilisateur, le lead ou un agent de la carte de la demande marquent une réponse appliquée",
    ),
    (
        "request {id} was withdrawn: nothing to apply",
        "la demande {id} a été retirée : rien à appliquer",
    ),
    (
        "request {id} is not answered yet: nothing to apply",
        "la demande {id} n'a pas encore de réponse : rien à appliquer",
    ),
    ("request {id} is already applied", "la demande {id} est déjà appliquée"),
    (
        "a gesture needs a title: say what the user does",
        "un geste demande un titre : dites ce que l'utilisateur fait",
    ),
    (
        "a gesture needs a description: say why, the exact commands and how to undo",
        "un geste demande une description : dites pourquoi, les commandes exactes et comment défaire",
    ),
    ("request {id} is closed: ask a new one", "la demande {id} est close : posez-en une nouvelle"),
    (
        "{what} holds at most {max} characters: shorten it",
        "{what} : {max} caractères au plus ; raccourcissez",
    ),
    (
        "`{name}` cannot be {what}: give `user`, `lead` or an active {kind} role",
        "`{name}` ne peut pas être {what} : donnez `user`, `lead` ou un rôle {kind} actif",
    ),
    (
        "`{name}` cannot review its own work: name another reviewer",
        "`{name}` ne peut pas relire son propre travail : nommez un autre relecteur",
    ),
    (
        "there is no card {id}: name an existing parent",
        "il n'y a pas de carte {id} : nommez un parent qui existe",
    ),
    (
        "card {id} is in another project: name a parent of this card's project",
        "la carte {id} est dans un autre projet : nommez un parent du projet de cette carte",
    ),
    (
        "card {id} cannot be the parent of card {child}: that makes a cycle",
        "la carte {id} ne peut pas être le parent de la carte {child} : cela ferait un cycle",
    ),
    // Roles.
    (
        "`{name}` is not a role's name: choose another one",
        "`{name}` n'est pas un nom de rôle : choisissez-en un autre",
    ),
    (
        "a role's name is 1 to {max} characters among a-z, 0-9 and `-`",
        "le nom d'un rôle fait de 1 à {max} caractères parmi a-z, 0-9 et `-`",
    ),
    (
        "a role runs at least one instance: set `max_instances` to 1 or more",
        "un rôle lance au moins une instance : mettez `max_instances` à 1 ou plus",
    ),
    (
        "unknown harness `{id}`: use one of {list}",
        "harnais inconnu `{id}` : utilisez l'un de {list}",
    ),
    (
        "the harness `{id}` needs the network: set the role's network to `host`",
        "le harnais `{id}` a besoin du réseau : mettez le réseau du rôle à `host`",
    ),
    ("the role `{name}` is inactive: enable it", "le rôle `{name}` est inactif : activez-le"),
    (
        "the role `{name}` does not do this kind of run",
        "le rôle `{name}` ne fait pas ce genre d'exécution",
    ),
    ("a merge has no role, `{name}` given", "une fusion n'a pas de rôle, `{name}` donné"),
    ("a run on card {id} needs a role", "une exécution sur la carte {id} demande un rôle"),
    // What does not exist.
    ("there is no request {id}", "il n'y a pas de demande {id}"),
    ("there is no run {id}", "il n'y a pas de run {id}"),
    ("there is no project {id}", "il n'y a pas de projet {id}"),
    ("there is no card {id}", "il n'y a pas de carte {id}"),
    ("there is no harness `{id}`", "il n'y a pas de harnais `{id}`"),
    ("there is no role `{name}`", "il n'y a pas de rôle `{name}`"),
    (
        "there is no project `{slug}`: create it first",
        "il n'y a pas de projet `{slug}` : créez-le d'abord",
    ),
    ("there is no route `{path}`", "il n'y a pas de route `{path}`"),
    // The door.
    ("missing authentication", "authentification manquante"),
    ("missing bearer token", "jeton manquant"),
    ("invalid or revoked token", "jeton invalide ou révoqué"),
    ("Host `{host}` is not allowed", "l'hôte `{host}` n'est pas autorisé"),
    ("Origin `{origin}` is not allowed", "l'origine `{origin}` n'est pas autorisée"),
    ("name the project: `?project=<slug>`", "nommez le projet : `?project=<slug>`"),
    (
        "run {run} is over: nothing reaches it any more",
        "l'exécution {run} est finie : plus rien ne l'atteint",
    ),
    (
        "run {run} is not a merge of card {card}",
        "l'exécution {run} n'est pas une fusion de la carte {card}",
    ),
];

/// Words a value may be, English then French: the fragments the rules complete a sentence with.
const WORDS: &[(&str, &str)] = &[
    ("edit a card", "modifier une carte"),
    ("take a card", "prendre une carte"),
    ("relaunch a card", "relancer une carte"),
    ("archive a card", "archiver une carte"),
    ("accept or dismiss a proposal", "accepter ou écarter une proposition"),
    ("stop or message a run", "arrêter une exécution ou lui écrire"),
    ("comment", "commenter"),
    ("use the notepad", "utiliser le bloc-notes"),
    ("a note", "Une note"),
    ("freeze", "geler"),
    ("thaw", "dégeler"),
    ("ask a request", "poser une demande"),
    ("ask a gesture", "demander un geste"),
    ("the title of a gesture", "Le titre d'un geste"),
    ("deliver", "livrer"),
    ("a description", "Une description"),
    ("a comment", "Un commentaire"),
    ("a freeze reason", "Une raison de gel"),
    ("an answer", "Une réponse"),
    ("an assignee", "un responsable"),
    ("a reviewer", "un relecteur"),
    ("work", "de travail"),
    ("review", "de relecture"),
];

/// A pattern cut at its `{name}`s: literals around the names.
fn split(pattern: &str) -> (Vec<&str>, Vec<&str>) {
    let mut literals = Vec::new();
    let mut names = Vec::new();
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let close = rest[open..].find('}').map_or(rest.len(), |at| open + at);
        literals.push(&rest[..open]);
        names.push(&rest[open + 1..close]);
        rest = &rest[(close + 1).min(rest.len())..];
    }
    literals.push(rest);
    (literals, names)
}

/// The values of `sentence` if it is `pattern`, in the order of the pattern's names.
fn capture(pattern: &str, sentence: &str) -> Option<Vec<String>> {
    let (literals, names) = split(pattern);
    let mut rest = sentence.strip_prefix(literals[0])?;
    let mut values = Vec::new();
    for (i, _) in names.iter().enumerate() {
        let after = literals[i + 1];
        let end = if i + 1 == names.len() && after.is_empty() {
            rest.len()
        } else if i + 1 == names.len() {
            rest.len().checked_sub(after.len()).filter(|at| rest.ends_with(after) && *at > 0)?
        } else {
            rest.find(after).filter(|at| *at > 0)?
        };
        values.push(rest[..end].to_owned());
        rest = &rest[end + after.len()..];
    }
    rest.is_empty().then_some(values)
}

fn word(value: &str) -> String {
    WORDS
        .iter()
        .find(|(en, _)| *en == value)
        .map_or_else(|| value.to_owned(), |(_, fr)| (*fr).to_owned())
}

/// `sentence` in French when a pattern knows it, else `None`. The pattern with the most words of its own
/// wins: « there is no project `x`: create it first » is not « there is no project {id} ».
pub fn french(sentence: &str) -> Option<String> {
    let (best, values) = PATTERNS
        .iter()
        .filter_map(|pattern| Some((pattern, capture(pattern.0, sentence)?)))
        .max_by_key(|(pattern, _)| split(pattern.0).0.iter().map(|l| l.len()).sum::<usize>())?;
    let (_, names) = split(best.0);
    let mut out = best.1.to_owned();
    for (name, value) in names.iter().zip(values) {
        out = out.replace(&format!("{{{name}}}"), &word(&value));
    }
    Some(out)
}

/// The sentence in the language asked for (`Accept-Language`'s first tag): French or what it was.
pub fn localize(sentence: &str, accept_language: Option<&str>) -> String {
    let wants_french = accept_language
        .and_then(|list| list.split(',').next())
        .is_some_and(|tag| tag.trim().to_ascii_lowercase().starts_with("fr"));
    if wants_french { french(sentence) } else { None }.unwrap_or_else(|| sentence.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(pattern: &str) -> String {
        let (_, names) = split(pattern);
        names.iter().fold(pattern.to_owned(), |out, name| out.replace(&format!("{{{name}}}"), "7"))
    }

    #[test]
    fn every_pattern_finds_itself_and_keeps_its_values() {
        for (en, fr) in PATTERNS {
            let (_, en_names) = split(en);
            let (_, fr_names) = split(fr);
            let mut a = en_names.clone();
            let mut b = fr_names;
            a.sort_unstable();
            b.sort_unstable();
            assert_eq!(a, b, "{en}: the French pattern holds other values");
            let sentence = fill(en);
            let said = french(&sentence).unwrap_or_else(|| panic!("{en}: no match"));
            assert_eq!(said, fill(fr), "{en}: caught by another pattern, or lost a value");
        }
    }

    #[test]
    fn a_sentence_with_values_is_filled_in_french() {
        assert_eq!(
            french("card 12 is frozen: thaw it first").as_deref(),
            Some("la carte 12 est gelée : dégelez-la d'abord"),
        );
        assert_eq!(
            french("only the user or the lead may edit a card").as_deref(),
            Some("seuls l'utilisateur ou le lead peuvent modifier une carte"),
        );
        assert_eq!(
            french("a comment holds at most 5 characters: shorten it").as_deref(),
            Some("Un commentaire : 5 caractères au plus ; raccourcissez"),
        );
    }

    #[test]
    fn what_no_pattern_knows_stays_as_it_was() {
        assert_eq!(localize("the disk is full", Some("fr")), "the disk is full");
        assert_eq!(
            localize("card 1 is frozen: thaw it first", None),
            "card 1 is frozen: thaw it first"
        );
        assert_eq!(
            localize("card 1 is frozen: thaw it first", Some("en")),
            "card 1 is frozen: thaw it first"
        );
        assert!(
            localize("card 1 is frozen: thaw it first", Some("fr-CH, en;q=0.8"))
                .starts_with("la carte")
        );
    }
}
