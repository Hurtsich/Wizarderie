//! Test 15, played by `make e2e` on the release binary: a card put in `todo` is worked on by the
//! fake agent, in the sandbox, and handed over.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::time::{Duration, Instant};

use support::{Rig, sandbox, wait};

#[test]
#[ignore = "the release binary: `make e2e`"]
fn t15_a_card_put_in_todo_is_in_review_within_30_s() {
    if !sandbox() {
        return;
    }
    let rig = Rig::with_project();
    rig.run(&["role", "set", "worker", "--harness", "fake"]).ok();
    let script = "fake:\ncommit hello.txt hello\ncomment done\nmove review";
    let args = ["--json", "card", "create", "smoke", "-d", script, "--assignee", "worker"];
    let id = rig.run(&args).json()["id"].as_i64().unwrap();

    let start = Instant::now();
    rig.run(&["card", "move", &id.to_string(), "todo"]).ok();
    wait("the card in review", || (rig.card(id)["status"] == "review").then_some(()));
    let runs = wait("the end of the run", || {
        let runs = rig.get(&format!("/api/cards/{id}/runs"));
        (!runs[0]["ended_at"].is_null()).then_some(runs)
    });
    assert!(start.elapsed() < Duration::from_secs(30));
    assert_eq!(runs.as_array().unwrap().len(), 1, "{runs}");
    assert_eq!(runs[0]["outcome"], "succeeded");
    assert_eq!(runs[0]["cause"], "delivered");
    assert_eq!(runs[0]["sandboxed"], true);
}
