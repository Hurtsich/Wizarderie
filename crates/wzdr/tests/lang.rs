//! `WZDR_LANG=fr`: the command line's own sentences are French; without it, and for whatever a
//! machine or a harness reads, they stay English.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{Ran, Rig};

fn french(rig: &Rig, args: &[&str]) -> Ran {
    rig.command(args).env("WZDR_LANG", "fr").output().unwrap().into()
}

#[test]
fn the_help_speaks_the_language_asked_and_english_by_default() {
    let rig = Rig::bare();

    let help = french(&rig, &["--help"]).ok();
    for said in [
        "Un tableau de cartes",
        "Utilisation : wzdr [OPTIONS] <COMMANDE>",
        "Commandes :",
        "Lancer le serveur du tableau",
        "Options :",
        "Afficher la version",
    ] {
        assert!(help.contains(said), "`{said}` is not in:\n{help}");
    }
    assert!(!help.contains("Usage:") && !help.contains("Print help"), "{help}");
    let nested = french(&rig, &["card", "create", "-h"]).ok();
    for said in [
        "Créer une carte",
        "Arguments :",
        "[valeurs possibles : low, medium, high, urgent]",
        "La colonne où elle naît",
        "Afficher l'aide",
    ] {
        assert!(nested.contains(said), "`{said}` is not in:\n{nested}");
    }
    assert!(!nested.contains("possible values"), "{nested}");

    let english = rig.run(&["--help"]).ok();
    assert!(english.contains("Usage: wzdr [OPTIONS] <COMMAND>"), "{english}");
    assert!(english.contains("Run the server of the board"), "{english}");
}

#[test]
fn a_usage_error_is_french_on_the_same_stream_with_the_same_code() {
    let rig = Rig::bare();
    let cases: &[(&[&str], &str, &str)] = &[
        (&["board", "--nope"], "erreur : argument inattendu '--nope'", "error: unexpected"),
        (&["boad"], "conseil : commande proche : 'board'", "a similar subcommand"),
        (&["card", "move"], "il manque des arguments obligatoires", "required arguments"),
        (&["card", "move", "1", "nowhere"], "valeur 'nowhere' refusée", "invalid value"),
        (&["run", "show", "abc"], "valeur 'abc' refusée pour '<ID>' :", "invalid value"),
        (&["setup", "--status", "--yes"], "ne va pas avec '--yes'", "cannot be used with"),
        (&["--url"], "une valeur est attendue pour", "a value is required"),
    ];
    for (args, said, english) in cases {
        let ran = french(&rig, args);
        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{args:?}: {}", ran.err);
        assert!(ran.err.contains(said), "{args:?}: {}", ran.err);
        assert!(ran.err.contains("Pour en savoir plus"), "{args:?}: {}", ran.err);
        let ran = rig.run(args);
        assert_eq!(ran.code, 2, "{args:?}");
        assert!(ran.err.contains(english), "{args:?}: {}", ran.err);
    }
    // A command with no subcommand shows its help, as in English.
    let ran = french(&rig, &["card"]);
    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert!(ran.err.contains("Commandes :"), "{}", ran.err);
}

#[test]
fn the_sentences_of_a_command_follow_the_language_and_json_does_not() {
    let nobody = Rig::bare();
    let ran = french(&nobody, &["board"]);
    assert_eq!(ran.code, 3);
    assert!(ran.err.contains("aucun serveur ne tourne"), "{}", ran.err);
    assert!(nobody.run(&["board"]).err.contains("no server is running"));

    let rig = Rig::with_project();
    for (args, said, english) in [
        (&["board"][..], "Le tableau est vide.", "The board is empty."),
        (&["request", "list"][..], "Aucune demande.", "No request."),
        (&["awaiting"][..], "rien ne vous attend", "nothing waits for you"),
    ] {
        assert_eq!(french(&rig, args).ok().trim_end(), said);
        assert_eq!(rig.run(args).ok().trim_end(), english);
    }
    let id = rig.run(&["--json", "card", "create", "une"]).json()["id"].to_string();
    let shown = french(&rig, &["card", "show", &id]).ok();
    assert!(shown.contains("Aucun commentaire."), "{shown}");
    // Why the card waits: the server words it in English, the command line in the language asked.
    let waits = "Attend dans le backlog d'être passée en `todo`.";
    let in_english = "Waits in the backlog until it is moved to `todo`.";
    assert_eq!(shown.lines().last(), Some(waits), "{shown}");
    assert_eq!(french(&rig, &["why", &id]).ok().trim_end(), waits);
    assert_eq!(rig.run(&["card", "show", &id]).ok().lines().last(), Some(in_english));
    assert_eq!(rig.run(&["why", &id]).ok().trim_end(), in_english);
    let json = french(&rig, &["--json", "why", &id]).ok();
    assert_eq!(json, rig.run(&["--json", "why", &id]).ok());
    // A refusal decided on this side of the wire, and one the server words.
    let refused = french(&rig, &["card", "edit", &id]);
    assert_eq!(refused.code, 2);
    assert!(refused.err.contains("rien à changer"), "{}", refused.err);
    french(&rig, &["card", "archive", &id]).ok();
    let refused = french(&rig, &["card", "move", &id, "todo"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("archivée"), "{}", refused.err);

    // With `--json`, the document and its keys do not change; an error's message follows the language.
    let nobody_json = french(&nobody, &["--json", "board"]);
    let error: serde_json::Value = serde_json::from_str(&nobody_json.err).unwrap();
    assert_eq!(error["error"]["code"], "unreachable");
    let message = error["error"]["message"].as_str().unwrap();
    assert!(message.contains("aucun serveur"), "{message}");
    let json = french(&rig, &["--json", "request", "list"]).ok();
    assert_eq!(json, rig.run(&["--json", "request", "list"]).ok());
}

#[test]
fn what_a_harness_reads_stays_english() {
    let rig = Rig::with_project();
    let mut command = rig.command(&["lead", "hook", "stop"]);
    command.env("WZDR_LANG", "fr").env("WZDR_TOKEN", rig.lead_token());
    let ran = rig.feed(command, "{}");
    let said = ran.ok();
    assert!(said.contains("Start the watch"), "{said}");
}
