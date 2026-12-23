//! The journal, its subscribers, and what the dispatcher reads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, CardPatch, EndCause, NewCard, NewFreeze, NewProject, NewRequest, ProjectPatch,
    RequestAnswer, RequestForm, RequestKind, Role, RunKind, Status, Usage, Verdict,
};
use wzdr_core::ports::HarnessInfo;
use wzdr_core::snapshot::Launch;
use wzdr_store::{Claimed, RunEnding, Store};

const USER: Actor = Actor::Human;
const LEAD: Actor = Actor::Lead;

fn project(slug: &str) -> NewProject {
    NewProject {
        slug: slug.into(),
        name: "Demo".into(),
        repo: format!("/srv/{slug}"),
        main_branch: None,
        verify_cmd: None,
    }
}

fn new_card(status: Status, proposal: bool) -> NewCard {
    NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(status),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal,
    }
}

fn card(store: &Store, status: Status) -> CardId {
    store.create_card(&USER, &new_card(status, false), 2).unwrap().id
}

fn launch(store: &Store, card: CardId, kind: RunKind) -> Launch {
    let role = match kind {
        RunKind::Work => Some("worker"),
        RunKind::Review => Some("qc"),
        RunKind::Merge => None,
    };
    Launch {
        card,
        kind,
        role: role.map(str::to_owned),
        instance: role.map(|_| 1),
        harness: role.map(|_| "claude-code".to_owned()),
        entry_seq: store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    }
}

fn claim(store: &Store, card: CardId, kind: RunKind, now: i64) -> Claimed {
    store.claim_run(&launch(store, card, kind), now).unwrap()
}

fn ending() -> RunEnding {
    RunEnding {
        cause: EndCause::HarnessError,
        note: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    }
}

/// The call succeeds and journals exactly `kinds`, in this order.
fn writes<T>(store: &Store, kinds: &[&str], call: impl FnOnce() -> Result<T, Error>) -> T {
    let before = store.last_event_id().unwrap();
    let value = call().unwrap_or_else(|e| panic!("{kinds:?}: {e}"));
    let written: Vec<String> =
        store.events_after(before, 100).unwrap().into_iter().map(|e| e.kind).collect();
    assert_eq!(written, kinds);
    value
}

/// The call is refused and journals nothing.
fn refused<T: std::fmt::Debug>(store: &Store, call: impl FnOnce() -> Result<T, Error>) {
    let before = store.last_event_id().unwrap();
    let result = call();
    assert!(result.is_err(), "{result:?}");
    assert_eq!(store.last_event_id().unwrap(), before, "{result:?}");
}

#[test]
fn t5_one_mutation_one_event() {
    let s = &Store::open_in_memory(1).unwrap();
    let harness = HarnessInfo {
        id: "claude-code".into(),
        available: true,
        version: None,
        detail: String::new(),
        reason: None,
        needs_network: true,
        suspension: None,
    };

    // Projects, roles, settings.
    let p = project("demo");
    writes(s, &["project.created"], || s.create_project(&USER, &p, 1));
    refused(s, || s.create_project(&LEAD, &project("other"), 1));
    refused(s, || s.create_project(&USER, &p, 1));
    let twice = s.create_project(&USER, &p, 1);
    assert!(matches!(twice, Err(Error::Conflict(m)) if m.contains("`demo`")));
    refused(s, || s.create_project(&USER, &project("../up"), 1));
    let patch = ProjectPatch {
        merge_mode: None,
        name: Some("New".into()),
        main_branch: None,
        verify_cmd: None,
        description: None,
        status: None,
    };
    writes(s, &["project.updated"], || s.update_project(&USER, "demo", &patch, 1));
    writes(s, &[], || s.update_project(&USER, "demo", &patch, 1));
    refused(s, || s.update_project(&LEAD, "demo", &patch, 1));
    let checked = |command: &str, branch: &str| ProjectPatch {
        merge_mode: None,
        name: None,
        main_branch: Some(branch.into()),
        verify_cmd: Some(command.into()),
        description: None,
        status: None,
    };
    let set = writes(s, &["project.updated"], || {
        s.update_project(&USER, "demo", &checked("make check", "trunk"), 1)
    });
    assert_eq!(
        (set.verify_cmd.as_deref(), set.main_branch.as_str()),
        (Some("make check"), "trunk")
    );
    // An empty command clears it; an empty branch changes nothing.
    let cleared =
        writes(s, &["project.updated"], || s.update_project(&USER, "demo", &checked("", ""), 1));
    assert_eq!((cleared.verify_cmd, cleared.main_branch.as_str()), (None, "trunk"));

    let role = Role { name: "writer".into(), builtin: true, ..s.roles().unwrap().pop().unwrap() };
    let saved =
        writes(s, &["role.saved"], || s.save_role(&USER, &role, std::slice::from_ref(&harness), 1));
    assert!(!saved.builtin, "the caller does not say what is built in");
    writes(s, &[], || s.save_role(&USER, &role, std::slice::from_ref(&harness), 1));
    refused(s, || s.save_role(&LEAD, &role, std::slice::from_ref(&harness), 1));
    refused(s, || s.save_role(&USER, &role, &[], 1));

    writes(s, &["role.saved"], || s.seed_role_prompt("worker", "work well", 1));
    writes(s, &[], || s.seed_role_prompt("worker", "work better", 1));
    refused(s, || s.seed_role_prompt("nobody", "x", 1));

    writes(s, &["setting.changed"], || s.set_setting(&USER, "dispatcher.paused", "on", 1));
    writes(s, &[], || s.set_setting(&USER, "dispatcher.paused", "on", 1));
    refused(s, || s.set_setting(&LEAD, "dispatcher.paused", "off", 1));
    refused(s, || s.set_setting(&USER, "dispatcher.paused", "maybe", 1));
    refused(s, || s.set_setting(&USER, "harness.resumed.claude-code", "1", 1));

    writes(s, &["harness.resumed"], || s.note_harness_resumed(&USER, "claude-code", 7));
    refused(s, || s.note_harness_resumed(&USER, "", 8));
    refused(s, || s.note_harness_resumed(&LEAD, "claude-code", 8));
    assert_eq!(s.settings().unwrap().max_runs, 3, "the resume is no setting");
    assert_eq!(s.dispatch_facts().unwrap().resumed_at, [("claude-code".to_owned(), 7)]);

    // Cards.
    let id =
        writes(s, &["card.created"], || s.create_card(&USER, &new_card(Status::Todo, false), 2)).id;
    refused(s, || s.create_card(&USER, &new_card(Status::Done, false), 2));
    let title = CardPatch {
        pull_request: None,
        title: Some("B".into()),
        description: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        repo: None,
    };
    writes(s, &["card.updated"], || s.update_card(&USER, id, &title, 3));
    writes(s, &["card.commented"], || s.comment(&LEAD, id, "hello", 3));
    refused(s, || s.comment(&LEAD, id, "  ", 3));

    let freeze = NewFreeze { reason: "waits".into(), until_cards: Vec::new(), until_request: None };
    writes(s, &["card.frozen"], || s.freeze_card(&LEAD, id, &freeze, 3));
    refused(s, || s.claim_run(&launch(s, id, RunKind::Work), 3));
    writes(s, &["card.unfrozen"], || s.unfreeze_card(&LEAD, id, 3));
    refused(s, || s.unfreeze_card(&LEAD, id, 3));
    writes(s, &["card.relaunched"], || s.relaunch_card(&LEAD, id, 3));

    // A run, from its claim to its end.
    let work =
        writes(s, &["card.moved", "run.started"], || s.claim_run(&launch(s, id, RunKind::Work), 4));
    let agent = &s.actor_for(&work.token).unwrap().unwrap();
    let run = work.run.id;
    refused(s, || s.update_card(agent, id, &title, 4));
    let elsewhere =
        writes(s, &["card.created"], || s.create_card(&USER, &new_card(Status::Backlog, false), 4))
            .id;
    refused(s, || s.freeze_card(agent, elsewhere, &freeze, 4));
    let question = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["try it".into()], ..Default::default() },
        freeze: false,
    };
    refused(s, || s.ask(agent, elsewhere, &question, 4));
    refused(s, || s.relaunch_card(&LEAD, id, 4));
    refused(s, || s.archive_card(&LEAD, id, 4));
    writes(s, &["run.session"], || s.set_run_session(run, "s-1", 4));
    refused(s, || s.set_run_session(999, "s-1", 4));
    let note = serde_json::json!({"comment_id": 1, "delivered": false});
    writes(s, &["run.message"], || s.note_run(run, "run.message", note.clone(), 4));
    writes(s, &["run.nudged"], || s.note_run(run, "run.nudged", serde_json::json!({}), 4));
    refused(s, || s.note_run(run, "card.merged", serde_json::json!({}), 4));
    writes(s, &["server.started"], || s.note_system("server.started", note.clone(), 4));
    refused(s, || s.note_system("run.ended", serde_json::json!({}), 4));
    writes(s, &["card.moved"], || s.move_card(agent, id, Status::Review, None, None, 4));
    refused(s, || s.move_card(agent, id, Status::Done, None, None, 4));
    writes(s, &["run.ended"], || s.end_run(run, &ending(), 5));
    writes(s, &[], || s.end_run(run, &ending(), 5));
    refused(s, || s.end_run(999, &ending(), 5));

    writes(s, &["card.reviewed"], || {
        s.review_card(&USER, id, Verdict::Changes, Some("redo"), None, 6)
    });
    refused(s, || s.review_card(&USER, id, Verdict::Approve, None, None, 6));
    writes(s, &["card.moved"], || s.move_card(&USER, id, Status::Review, None, None, 6));
    writes(s, &["card.reviewed"], || {
        s.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 6)
    });
    writes(s, &["card.validated"], || s.move_card(&LEAD, id, Status::Done, None, Some("abc"), 7));
    refused(s, || s.move_card(&LEAD, id, Status::Todo, None, None, 7));

    // The merge queue.
    let merge = claim(s, id, RunKind::Merge, 8).run.id;
    writes(s, &["card.returned"], || s.return_card(merge, id, EndCause::VerifyFailed, "red", 8));
    refused(s, || s.return_card(merge, id, EndCause::VerifyFailed, "red", 8));
    s.end_run(merge, &ending(), 8).unwrap();
    s.move_card(&USER, id, Status::Done, None, Some("def"), 8).unwrap();
    let merge = claim(s, id, RunKind::Merge, 9).run.id;
    writes(s, &["card.merged"], || s.mark_merged(merge, id, "def", &[], 9));
    refused(s, || s.mark_merged(merge, 999, "def", &[], 9));
    s.end_run(merge, &ending(), 9).unwrap();
    writes(s, &["card.reopened"], || s.move_card(&USER, id, Status::Todo, None, None, 9));

    // Requests.
    let ask = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["try it".into()], ..Default::default() },
        freeze: true,
    };
    let first = writes(s, &["request.asked", "card.frozen"], || s.ask(&LEAD, id, &ask, 10)).id;
    let answer =
        RequestAnswer { choice: Some("passed".into()), values: Default::default(), text: None };
    refused(s, || s.answer(&LEAD, first, &answer, 10));
    writes(s, &["request.answered", "card.unfrozen"], || s.answer(&USER, first, &answer, 10));
    refused(s, || s.withdraw(&USER, first, 10));
    let second = writes(s, &["request.asked", "card.frozen"], || s.ask(&LEAD, id, &ask, 10)).id;
    writes(s, &["request.withdrawn", "card.unfrozen"], || s.withdraw(&LEAD, second, 10));

    // Taking, triage, archiving.
    let taken = card(s, Status::Todo);
    writes(s, &["card.updated", "card.moved"], || s.take_card(&LEAD, taken, 11));
    let again = writes(s, &[], || s.take_card(&LEAD, taken, 12));
    assert_eq!(again.updated_at, 11, "a card already taken is not written again");
    refused(s, || s.take_card(agent, taken, 11));
    for (accept, kind) in [(true, "proposal.accepted"), (false, "proposal.dismissed")] {
        let new = new_card(Status::Backlog, true);
        let proposal = s.create_card(&USER, &new, 11).unwrap().id;
        writes(s, &[kind], || s.triage_proposal(&LEAD, proposal, accept, Some("why"), 11));
        refused(s, || s.triage_proposal(&LEAD, proposal, accept, None, 11));
    }
    writes(s, &["card.archived"], || s.archive_card(&LEAD, taken, 12));
    refused(s, || s.archive_card(&LEAD, taken, 12));

    writes(s, &["lead.session"], || s.set_lead_session("claude-code", "s-2", 13));
    writes(s, &[], || s.set_lead_session("claude-code", "s-2", 13));
    writes(s, &[], || s.set_lead_cursor(5, 13));
    writes(s, &[], || s.set_lead_cursor(3, 13));
    assert_eq!(s.lead_state().unwrap().cursor, 5, "never backwards");
    writes(s, &[], || s.ensure_tokens(13));
}

#[test]
fn t17_subscribers_get_each_committed_event_in_order() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let live = store.subscribe();
    store.create_project(&USER, &project("demo"), 1).unwrap();
    let id = card(&store, Status::Todo);

    let raw = Connection::open(&path).unwrap();
    raw.execute_batch(
        "CREATE TRIGGER no_update BEFORE UPDATE ON cards
         BEGIN SELECT RAISE(ABORT, 'no update'); END",
    )
    .unwrap();
    // `request.asked` is recorded before the freeze fails: the whole mutation is rolled back.
    let ask = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["try it".into()], ..Default::default() },
        freeze: true,
    };
    assert!(store.ask(&USER, id, &ask, 3).is_err());
    assert_eq!(store.requests(None, false).unwrap(), []);
    raw.execute_batch("DROP TRIGGER no_update").unwrap();
    store.ask(&USER, id, &ask, 4).unwrap();

    let received: Vec<_> = live.try_iter().collect();
    let journal = store.events_after(0, 100).unwrap();
    assert_eq!(received, journal);
    let kinds: Vec<_> = received.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["project.created", "card.created", "request.asked", "card.frozen"]);
    assert_eq!(store.events_after(journal[0].id, 2).unwrap(), journal[1..3]);
}

#[test]
fn t18_the_dispatcher_reads_the_runs_newest_first_and_the_open_request() {
    let store = Store::open_in_memory(1).unwrap();
    store.create_project(&USER, &project("demo"), 1).unwrap();
    let id = card(&store, Status::Todo);
    let gone = card(&store, Status::Todo);
    store.archive_card(&USER, gone, 2).unwrap();

    let mut runs = Vec::new();
    for now in [10, 20] {
        let run = claim(&store, id, RunKind::Work, now).run.id;
        store.end_run(run, &ending(), now + 1).unwrap();
        runs.push(run);
    }
    store.relaunch_card(&USER, id, 25).unwrap();
    runs.push(claim(&store, id, RunKind::Work, 30).run.id);
    runs.reverse();

    let ask = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["try it".into()], ..Default::default() },
        freeze: false,
    };
    let request = store.ask(&USER, id, &ask, 31).unwrap().id;

    let facts = store.dispatch_facts().unwrap();
    assert_eq!(facts.cards.len(), 1, "an archived card is left out");
    let found = &facts.cards[0];
    assert_eq!(found.runs.iter().map(|r| r.id).collect::<Vec<_>>(), runs);
    assert_eq!(found.runs.iter().map(|r| r.entry_seq).collect::<Vec<_>>(), [2, 1, 1]);
    assert_eq!(found.open_request, Some(request));
    assert_eq!(found.author_harness.as_deref(), Some("claude-code"));
    assert_eq!((found.branch_ahead, found.project_problem.as_ref()), (None, None));
    assert_eq!(facts.active.iter().map(|r| r.id).collect::<Vec<_>>(), [runs[0]]);
    let [(harness, recent)] = &facts.recent_by_harness[..] else {
        panic!("{:?}", facts.recent_by_harness)
    };
    assert_eq!(harness, "claude-code");
    assert_eq!(recent.iter().map(|r| r.id).collect::<Vec<_>>(), runs[1..]);
    assert_eq!(facts.roles.len(), 3);

    let answer =
        RequestAnswer { choice: Some("passed".into()), values: Default::default(), text: None };
    store.answer(&USER, request, &answer, 32).unwrap();
    assert_eq!(store.dispatch_facts().unwrap().cards[0].open_request, None);
    let again = store.ask(&USER, id, &ask, 33).unwrap().id;
    store.withdraw(&USER, again, 34).unwrap();
    assert_eq!(store.dispatch_facts().unwrap().cards[0].open_request, None);
}
