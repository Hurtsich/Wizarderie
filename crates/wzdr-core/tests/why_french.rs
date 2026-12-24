//! The reason a card waits, in French: every reason, and the places where French turns differently.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::model::{EndCause, RunKind};
use wzdr_core::snapshot::Why;

fn says(why: Why, sentence: &str) {
    assert_eq!(why.french_sentence(), sentence, "{why:?}");
}

const AT: &str = "1970-01-01 00:00:00 UTC";

#[test]
fn a_start_names_what_and_who() {
    let launch = |kind, role: Option<&str>, instance| Why::WillLaunch {
        kind,
        role: role.map(String::from),
        instance,
    };
    says(
        launch(RunKind::Work, Some("w"), Some(2)),
        "Démarre au prochain tour : le travail par w-2.",
    );
    says(launch(RunKind::Review, None, None), "Démarre au prochain tour : une relecture.");
    says(launch(RunKind::Merge, None, None), "Démarre au prochain tour : la fusion de sa branche.");
}

#[test]
fn a_freeze_says_what_it_waits_for() {
    let frozen = |until_cards, until_request| Why::Frozen {
        by: "lead".into(),
        reason: "after\n the release.".into(),
        until_cards,
        until_request,
    };
    says(frozen(vec![], None), "Est gelée par lead : after the release.");
    says(frozen(vec![3], None), "Est gelée par lead (jusqu'à la carte 3) : after the release.");
    says(
        frozen(vec![3, 4], None),
        "Est gelée par lead (jusqu'aux cartes 3, 4) : after the release.",
    );
    says(frozen(vec![], Some(5)), "Est gelée par lead (jusqu'à la demande 5) : after the release.");
    says(
        frozen(vec![3], Some(5)),
        "Est gelée par lead (jusqu'à la carte 3 et à la demande 5) : after the release.",
    );
}

#[test]
fn a_cause_is_elided_before_a_vowel() {
    let retry = |after| Why::RetryScheduled { at: 0, after };
    says(
        retry(EndCause::Timeout),
        &format!("Sera retentée le {AT}, parce qu'il a dépassé sa durée maximale."),
    );
    says(
        retry(EndCause::Blocked),
        &format!("Sera retentée le {AT}, parce qu'un outil nécessaire lui a été refusé."),
    );
    says(
        Why::HarnessSuspended {
            harness: "h".into(),
            cause: EndCause::HarnessLimit,
            since: 0,
            next_trial_at: 0,
        },
        &format!(
            "Attend : le harnais `h` est suspendu depuis le {AT} parce que le harnais a atteint sa \
             limite d'usage, avec un essai prévu le {AT}."
        ),
    );
}

#[test]
fn a_running_card_says_by_whom() {
    let running = |kind| Why::Running { run: 7, kind, who: "w-1".into(), since: 0 };
    says(running(RunKind::Work), &format!("Est travaillée par w-1 depuis le {AT} (exécution 7)."));
    says(running(RunKind::Review), &format!("Est relue par w-1 depuis le {AT} (exécution 7)."));
    says(running(RunKind::Merge), &format!("Est en cours de fusion depuis le {AT} (exécution 7)."));
}

#[test]
fn every_other_reason() {
    let s = String::from;
    let approved = |delegation| Why::AwaitingValidation { approved_by: s("qc"), delegation };
    let cases = [
        (Why::Backlog, "Attend dans le backlog d'être passée en `todo`."),
        (Why::Proposal, "Attend que le lead ou l'utilisateur accepte la proposition."),
        (Why::Paused, "Attend : le lancement est en pause."),
        (Why::Merged { sha: s("abc") }, "Est fusionnée en abc."),
        (Why::NothingToMerge, "Est terminée et n'avait rien à fusionner."),
        (Why::AwaitingAnswer { request: 5 }, "Attend la réponse de l'utilisateur à la demande 5."),
        (
            Why::NoAssignee,
            "N'a pas de responsable : nommer un rôle du service, l'utilisateur ou le lead.",
        ),
        (
            Why::AssigneeActs { who: s("user") },
            "C'est à user de la traiter : aucun agent n'est lancé.",
        ),
        (Why::RoleUnknown { role: s("r") }, "Nomme le rôle `r`, qui n'existe pas pour ce service."),
        (Why::RoleInactive { role: s("r") }, "Attend : le rôle `r` est désactivé."),
        (Why::NoReviewer, "N'a pas de relecteur : aucun rôle de relecture n'est actif."),
        (
            Why::NoIndependentReviewer { author_harness: s("h") },
            "N'a pas de relecteur indépendant : `review.cross_harness` vaut `require` et l'auteur \
             tournait sur `h`.",
        ),
        (
            Why::ReviewerActs { who: s("user") },
            "C'est à user de la relire : aucun agent n'est lancé.",
        ),
        (
            Why::HarnessUnavailable { harness: s("h"), reason: None, detail: s("gone.") },
            "Attend : le harnais `h` est indisponible (gone).",
        ),
        (
            Why::SandboxUnavailable { detail: s("no bwrap") },
            "Attend : le bac à sable est indisponible (no bwrap).",
        ),
        (
            Why::NetworkRule { role: s("r"), harness: s("h") },
            "Ne peut pas démarrer : le rôle `r` n'a pas de réseau et le harnais `h` en a besoin.",
        ),
        (
            Why::RoleAtCap { role: s("r"), cap: 2 },
            "Attend une instance de `r` : son plafond de 2 est atteint.",
        ),
        (
            Why::BoardAtCap { cap: 1, ahead: vec![3] },
            "Attend une place du tableau : son plafond de 1 est atteint par la carte 3.",
        ),
        (
            Why::BoardAtCap { cap: 2, ahead: vec![3, 4] },
            "Attend une place du tableau : son plafond de 2 est atteint par les cartes 3, 4.",
        ),
        (
            Why::AlreadyRan { run: 7, cause: EndCause::Blocked },
            "A déjà eu son exécution pour cette étape (exécution 7 : un outil nécessaire lui a été refusé) : \
             la relancer pour réessayer.",
        ),
        (
            Why::ReworkCapReached { rounds: 3 },
            "A été renvoyée 3 fois : quelqu'un doit la regarder, puis la relancer.",
        ),
        (approved(false), "Est approuvée par qc et attend la validation de l'utilisateur."),
        (
            approved(true),
            "Est approuvée par qc et attend la validation de l'utilisateur ou du lead.",
        ),
        (Why::MergeQueued { behind: 4 }, "Attend la fusion de la carte 4."),
        (
            Why::ProjectNotReady { detail: s("no commit") },
            "Attend : le projet n'est pas prêt (no commit).",
        ),
    ];
    for (why, sentence) in cases {
        says(why, sentence);
    }
}
