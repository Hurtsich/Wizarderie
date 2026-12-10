//! `docs/workflow.md` names every state, cause and reason of the code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde::de::DeserializeOwned;
use wzdr_core::model::{EndCause, Status};
use wzdr_core::snapshot::Why;

const PAGE: &str = include_str!("../../../docs/workflow.md");

/// The variants serde knows for `T`, read from its refusal of one it does not.
fn variants<T: DeserializeOwned + std::fmt::Debug>(unknown: &str) -> Vec<String> {
    let refusal = serde_json::from_str::<T>(unknown).unwrap_err().to_string();
    let expected = refusal.split_once("expected").expect("serde lists the variants").1;
    expected.split('`').skip(1).step_by(2).map(String::from).collect()
}

#[test]
fn t15_the_page_names_every_state_cause_and_reason() {
    let names = [
        variants::<Status>("\"?\""),
        variants::<EndCause>("\"?\""),
        variants::<Why>(r#"{"code":"?"}"#),
    ];
    assert!(names.iter().all(|list| !list.is_empty()));
    let missing: Vec<&String> =
        names.iter().flatten().filter(|name| !PAGE.contains(&format!("`{name}`"))).collect();
    assert!(missing.is_empty(), "docs/workflow.md does not name {missing:?}");
}
