#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The name of a card's `work/` folder, as a run finds or makes it.

mod support;

use support::{Rig, wait};
use wzdr_core::model::{Actor, CardId, NewCard, Status};

fn card(rig: &Rig, title: &str) -> CardId {
    let new = NewCard {
        project: "demo".into(),
        title: title.into(),
        description: "what to do".into(),
        status: Some(Status::Todo),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: Some("user".into()),
        parent_id: None,
        proposal: false,
    };
    rig.store.create_card(&Actor::Human, &new, 4).unwrap().id
}

/// The names under `work/` once the card's session is running, which is after its folder is there.
async fn folders_of_a_run(rig: &Rig, card: CardId) -> Vec<String> {
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    wait("the session", || rig.store.run(run.id).unwrap().session).await;
    let mut names: Vec<String> = std::fs::read_dir(rig.home.join("projects/demo/work"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    drop(engine);
    names
}

#[tokio::test(flavor = "multi_thread")]
async fn an_accented_title_names_its_folder_without_cutting_a_word() {
    let rig = Rig::new();
    let card = card(&rig, "Un aperçu imprimable");
    rig.harness.then(card, "started\nturn; hold".to_owned());
    assert_eq!(folders_of_a_run(&rig, card).await, [format!("{card}-un-apercu-imprimable")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_made_under_an_earlier_name_is_still_the_card_s() {
    let rig = Rig::new();
    let card = card(&rig, "Un aperçu imprimable");
    let old = format!("{card}-un-aper-u-imprimable");
    std::fs::create_dir_all(rig.home.join("projects/demo/work").join(&old)).unwrap();
    rig.harness.then(card, "started\nturn; hold".to_owned());
    assert_eq!(folders_of_a_run(&rig, card).await, [old]);
}
