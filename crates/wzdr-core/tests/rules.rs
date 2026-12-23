//! The rules of the workflow (plan §7), as tables.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde::{Serialize, de::DeserializeOwned};
use wzdr_core::error::Error;
use wzdr_core::model::*;
use wzdr_core::ports::HarnessInfo;
use wzdr_core::rules::*;
use wzdr_core::snapshot::Why;

const CARD: CardId = 12;
const OTHER_CARD: CardId = 13;
const RUN: RunId = 5;
const HARNESS: &str = "claude-code";
const OTHER_HARNESS: &str = "other";

// ── Builders ────────────────────────────────────────────────────────────────

fn card(status: Status) -> Card {
    Card {
        pull_request: None,
        id: CARD,
        project_id: 1,
        parent_id: None,
        title: "A card".into(),
        description: String::new(),
        status,
        position: 1024.0,
        priority: Priority::Medium,
        assignee: Some("worker".into()),
        reviewer: Some("qc".into()),
        review_state: None,
        reviewed_by: None,
        reviewed_harness: None,
        approved_sha: None,
        validated_by: None,
        validated_at: None,
        validated_sha: None,
        delegated: false,
        returned_cause: None,
        frozen: None,
        proposal: None,
        gesture_for: None,
        entry_seq: 1,
        entered_at: 0,
        rework_rounds: 0,
        merged_sha: None,
        merged_at: None,
        created_by: "user".into(),
        created_at: 0,
        updated_at: 0,
        archived_at: None,
        repo: None,
    }
}

fn frozen(mut card: Card) -> Card {
    card.frozen = Some(Freeze {
        by: "lead".into(),
        reason: "waits".into(),
        since: 0,
        until_cards: vec![OTHER_CARD],
        until_request: None,
    });
    card
}

fn archived(mut card: Card) -> Card {
    card.archived_at = Some(1);
    card
}

/// Approved by a review role of `harness`, in `review`.
fn approved(harness: &str) -> Card {
    let mut card = card(Status::Review);
    card.review_state = Some(ReviewState::Approved);
    card.reviewed_by = Some("qc-1".into());
    card.reviewed_harness = Some(harness.into());
    card.approved_sha = Some("abc".into());
    card
}

fn role(name: &str, duty: Duty) -> Role {
    Role {
        name: name.into(),
        duty,
        harness: HARNESS.into(),
        model: None,
        effort: None,
        prompt: String::new(),
        skills: vec![],
        max_instances: 1,
        network: Network::Host,
        sandbox: SandboxMode::Enforced,
        builtin: false,
        active: true,
    }
}

fn roles() -> Vec<Role> {
    let mut idle = role("idle", Duty::Work);
    idle.active = false;
    vec![role("worker", Duty::Work), role("qc", Duty::Review), idle]
}

fn agent(role: &str, card: CardId, kind: RunKind, harness: &str) -> Actor {
    Actor::Agent { role: role.into(), instance: 2, run: RUN, card, kind, harness: harness.into() }
}

/// The agent working on the card.
fn worker() -> Actor {
    agent("worker", CARD, RunKind::Work, HARNESS)
}

/// The agent reviewing it.
fn qc() -> Actor {
    agent("qc", CARD, RunKind::Review, HARNESS)
}

/// A worker on another card.
fn stranger() -> Actor {
    agent("worker", OTHER_CARD, RunKind::Work, HARNESS)
}

fn facts() -> MoveFacts {
    MoveFacts {
        active_run: None,
        open_sub_cards: vec![],
        tip: Some("abc".into()),
        settings: Settings::default(),
        author_harness: Some(OTHER_HARNESS.into()),
    }
}

fn settings(rule: CrossHarness) -> Settings {
    Settings { cross_harness: rule, ..Settings::default() }
}

fn new_card() -> NewCard {
    NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    }
}

fn empty_patch() -> CardPatch {
    CardPatch {
        pull_request: None,
        title: None,
        description: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        repo: None,
    }
}

fn request() -> Request {
    Request {
        id: 3,
        card_id: CARD,
        kind: RequestKind::Decision,
        text: "which?".into(),
        form: RequestForm {
            options: vec![choice("a", true), choice("b", false)],
            ..Default::default()
        },
        asked_by: "worker-2".into(),
        run_id: Some(RUN),
        asked_at: 0,
        answer: None,
        answered_by: None,
        answered_at: None,
        withdrawn_at: None,
        applied_by: None,
        applied_at: None,
        applied_note: None,
    }
}

fn choice(id: &str, recommended: bool) -> Choice {
    Choice {
        id: id.into(),
        label: id.to_uppercase(),
        implies: String::new(),
        pros: vec![],
        cons: vec![],
        recommended,
    }
}

/// A decision with `options` options, the first one recommended.
fn new_request(options: usize) -> NewRequest {
    let options: Vec<Choice> = (1..=options).map(|i| choice(&format!("o{i}"), i == 1)).collect();
    NewRequest {
        kind: RequestKind::Decision,
        text: "which?".into(),
        form: RequestForm { options, why: "because".into(), ..Default::default() },
        freeze: false,
    }
}

fn answer(choice: &str) -> RequestAnswer {
    RequestAnswer { choice: Some(choice.into()), values: Default::default(), text: None }
}

fn field(id: &str, kind: FieldKind, required: bool) -> Field {
    Field { id: id.into(), label: id.to_uppercase(), kind, required }
}

fn with_text(mut answer: RequestAnswer, text: &str) -> RequestAnswer {
    answer.text = Some(text.into());
    answer
}

fn freeze(reason: &str) -> NewFreeze {
    NewFreeze { reason: reason.into(), until_cards: vec![], until_request: None }
}

fn status<T>(result: Result<T, Error>) -> u16 {
    result.map_or_else(|e| e.status(), |_| 200)
}

/// Runs one row of §7.2's table: each actor against the status expected.
#[track_caller]
fn row(rows: &[(Actor, u16)], check: impl Fn(&Actor) -> Result<(), Error>) {
    for (actor, expected) in rows {
        assert_eq!(status(check(actor)), *expected, "{actor:?}");
    }
}

fn user_and_lead_only() -> Vec<(Actor, u16)> {
    vec![(Actor::Human, 200), (Actor::Lead, 200), (worker(), 403), (qc(), 403)]
}

fn everybody_on_own_card() -> Vec<(Actor, u16)> {
    vec![(Actor::Human, 200), (Actor::Lead, 200), (worker(), 200), (stranger(), 403)]
}

// ── 1. Every row of §7.2 ────────────────────────────────────────────────────

#[test]
fn t1_create() {
    let roles = roles();
    for column in [Status::Backlog, Status::Todo, Status::InProgress, Status::Review] {
        let new = NewCard { status: Some(column), ..new_card() };
        row(&user_and_lead_only(), |a| check_create(a, &new, None, &roles));
    }
    let done = NewCard { status: Some(Status::Done), ..new_card() };
    row(&[(Actor::Human, 403), (Actor::Lead, 403), (worker(), 403)], |a| {
        check_create(a, &done, None, &roles)
    });
    let proposal = NewCard { proposal: true, ..new_card() };
    row(&[(worker(), 200), (qc(), 200)], |a| check_create(a, &proposal, None, &roles));
    let eager = NewCard { status: Some(Status::Todo), ..proposal };
    row(&[(worker(), 403)], |a| check_create(a, &eager, None, &roles));
}

#[test]
fn t1_edit() {
    let patch = CardPatch { title: Some("other".into()), ..empty_patch() };
    row(&user_and_lead_only(), |a| check_edit(a, &card(Status::Todo), &patch, None, &roles()));
}

#[test]
fn t1_move_between_columns() {
    let columns = [Status::Backlog, Status::Todo, Status::InProgress, Status::Review];
    for from in columns {
        for to in columns {
            let own = if from == Status::InProgress && to == Status::Review { 200 } else { 403 };
            let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), own)];
            row(&rows, |a| check_move(a, &card(from), to, &facts()).map(drop));
        }
    }
}

#[test]
fn t1_validate() {
    // The lead's own conditions are test 4; no agent ever validates.
    let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), 403), (qc(), 403)];
    row(&rows, |a| check_move(a, &approved(HARNESS), Status::Done, &facts()).map(drop));
}

#[test]
fn t1_reopen() {
    for to in [Status::Backlog, Status::Todo, Status::InProgress, Status::Review] {
        let rows = [(Actor::Human, 200), (Actor::Lead, 403), (worker(), 403)];
        row(&rows, |a| check_move(a, &card(Status::Done), to, &facts()).map(drop));
    }
}

#[test]
fn t1_take() {
    let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), 403)];
    row(&rows, |a| check_take(a, &card(Status::Todo)));
}

#[test]
fn t1_comment() {
    row(&everybody_on_own_card(), |a| check_comment(a, &card(Status::Todo), "done"));
}

#[test]
fn t1_verdict() {
    let rows = [
        (Actor::Human, 200),
        (Actor::Lead, 200),
        (qc(), 200),
        (agent("qc", OTHER_CARD, RunKind::Review, HARNESS), 403),
        (agent("qc", CARD, RunKind::Work, HARNESS), 403),
    ];
    let settings = Settings::default();
    row(&rows, |a| check_review(a, &card(Status::Review), Verdict::Approve, None, None, &settings));
    let mut leads = card(Status::Review);
    leads.assignee = Some("lead".into());
    row(&[(Actor::Lead, 403), (Actor::Human, 200)], |a| {
        check_review(a, &leads, Verdict::Approve, None, None, &settings)
    });
}

#[test]
fn t1_freeze_and_thaw() {
    row(&everybody_on_own_card(), |a| {
        check_freeze(a, &card(Status::Todo), &freeze("waits"), false)
    });
    row(&everybody_on_own_card(), |a| check_unfreeze(a, &frozen(card(Status::Todo))));
}

#[test]
fn t1_relaunch() {
    row(&user_and_lead_only(), |a| check_relaunch(a, &card(Status::Todo), false));
}

#[test]
fn t1_stop_or_message_a_run() {
    row(&user_and_lead_only(), check_run_control);
}

#[test]
fn t1_ask() {
    row(&everybody_on_own_card(), |a| check_ask(a, &card(Status::InProgress), &new_request(2)));
}

#[test]
fn t1_deliver() {
    row(&everybody_on_own_card(), |a| check_deliver(a, &card(Status::InProgress)));
}

#[test]
fn t1_answer() {
    let rows = [(Actor::Human, 200), (Actor::Lead, 403), (worker(), 403)];
    row(&rows, |a| check_answer(a, &request(), &answer("a")));
}

#[test]
fn t1_withdraw() {
    // The same label in a later run did not ask it.
    let later = Actor::Agent {
        role: "worker".into(),
        instance: 2,
        run: RUN + 1,
        card: CARD,
        kind: RunKind::Work,
        harness: HARNESS.into(),
    };
    let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), 200), (later, 403)];
    row(&rows, |a| check_withdraw(a, &request()));
}

#[test]
fn t1_triage() {
    let mut proposal = card(Status::Backlog);
    proposal.proposal = Some(Proposal::Open);
    row(&user_and_lead_only(), |a| check_triage(a, &proposal));
    row(&[(Actor::Human, 409)], |a| check_triage(a, &card(Status::Backlog)));
}

#[test]
fn t1_archive() {
    row(&user_and_lead_only(), |a| check_archive(a, &card(Status::Todo), false, false));
    let rows = [(Actor::Human, 200), (Actor::Lead, 403), (worker(), 403)];
    row(&rows, |a| check_archive(a, &card(Status::Done), false, false));
    row(&[(Actor::Human, 409)], |a| check_archive(a, &card(Status::Todo), true, false));
    row(&[(Actor::Human, 409)], |a| check_archive(a, &card(Status::Todo), false, true));
}

#[test]
fn t1_configuration() {
    let rows = [(Actor::Human, 200), (Actor::Lead, 403), (worker(), 403)];
    row(&rows, check_admin);
}

#[test]
fn t1_nothing_changes_on_an_archived_card() {
    let gone = archived(card(Status::Review));
    let user = Actor::Human;
    let mut proposal = gone.clone();
    proposal.proposal = Some(Proposal::Open);
    let results = [
        check_edit(&user, &gone, &empty_patch(), None, &roles()),
        check_move(&user, &gone, Status::Done, &facts()).map(drop),
        check_take(&user, &gone),
        check_comment(&user, &gone, "x"),
        check_review(&user, &gone, Verdict::Approve, None, None, &Settings::default()),
        check_freeze(&user, &gone, &freeze("x"), false),
        check_unfreeze(&user, &frozen(gone.clone())),
        check_relaunch(&user, &gone, false),
        check_archive(&user, &gone, false, false),
        check_triage(&user, &proposal),
        check_ask(&user, &gone, &new_request(2)),
        check_deliver(&user, &gone),
        check_claim(&gone, RunKind::Review, Some(&role("qc", Duty::Review))),
    ];
    for (n, result) in results.into_iter().enumerate() {
        assert_eq!(status(result), 409, "check {n}");
    }
}

#[test]
fn t1_who_holds_a_card() {
    let roles = roles();
    let create = |assignee: Option<&str>, reviewer: Option<&str>| {
        let new = NewCard {
            assignee: assignee.map(Into::into),
            reviewer: reviewer.map(Into::into),
            ..new_card()
        };
        status(check_create(&Actor::Human, &new, None, &roles))
    };
    assert_eq!(create(Some("worker"), Some("qc")), 200);
    assert_eq!(create(Some("lead"), Some("user")), 200);
    assert_eq!(create(Some(""), Some("")), 200);
    assert_eq!(create(Some("user"), Some("user")), 400);
    assert_eq!(create(Some("qc"), None), 400, "a review role does not work");
    assert_eq!(create(None, Some("worker")), 400, "a work role does not review");
    assert_eq!(create(Some("idle"), None), 400);
    assert_eq!(create(Some("nobody"), None), 400);

    let edit = |patch: CardPatch, parent: Option<&Card>| {
        status(check_edit(&Actor::Human, &card(Status::Todo), &patch, parent, &roles))
    };
    let empty = empty_patch;
    // The card is `worker` reviewed by `qc`: the new value is compared with the one that stays.
    assert_eq!(edit(CardPatch { reviewer: Some("user".into()), ..empty() }, None), 200);
    assert_eq!(edit(CardPatch { assignee: Some("qc".into()), ..empty() }, None), 400);
    let mut users = card(Status::Todo);
    users.assignee = Some("user".into());
    let both = CardPatch { reviewer: Some("user".into()), ..empty() };
    assert_eq!(status(check_edit(&Actor::Human, &users, &both, None, &roles)), 400);
    assert_eq!(edit(CardPatch { assignee: Some("idle".into()), ..empty() }, None), 400);

    let under = |id| CardPatch { parent_id: Some(id), ..empty() };
    let mut parent = card(Status::Todo);
    parent.id = OTHER_CARD;
    assert_eq!(edit(under(0), None), 200, "0 clears the parent");
    assert_eq!(edit(under(OTHER_CARD), Some(&parent)), 200);
    assert_eq!(edit(under(OTHER_CARD), None), 404);
    assert_eq!(edit(under(CARD), Some(&card(Status::Todo))), 400, "its own parent");
    parent.parent_id = Some(CARD);
    assert_eq!(edit(under(OTHER_CARD), Some(&parent)), 400, "a cycle of two");
    parent.parent_id = None;
    parent.project_id = 2;
    assert_eq!(edit(under(OTHER_CARD), Some(&parent)), 400, "another project");
    let orphan = NewCard { parent_id: Some(OTHER_CARD), ..new_card() };
    assert_eq!(status(check_create(&Actor::Human, &orphan, None, &roles)), 404);
}

#[test]
fn t1_what_a_role_may_be() {
    let harnesses = [HarnessInfo {
        id: HARNESS.into(),
        available: true,
        version: None,
        detail: String::new(),
        reason: None,
        needs_network: true,
        suspension: None,
    }];
    let check = |change: &dyn Fn(&mut Role)| {
        let mut it = role("my-role-2", Duty::Work);
        change(&mut it);
        status(check_role(&it, &harnesses))
    };
    assert_eq!(check(&|_| ()), 200);
    assert_eq!(check(&|r| r.name = "a".repeat(32)), 200);
    for name in ["user", "lead", "system", "", "Worker", "a_b", "é"] {
        assert_eq!(check(&|r| r.name = name.into()), 400, "{name}");
    }
    assert_eq!(check(&|r| r.name = "a".repeat(33)), 400);
    assert_eq!(check(&|r| r.max_instances = 0), 400);
    assert_eq!(check(&|r| r.harness = "unknown".into()), 400);
    assert_eq!(check(&|r| r.network = Network::None), 400);
    let mut offline = harnesses[0].clone();
    offline.needs_network = false;
    let mut alone = role("alone", Duty::Work);
    alone.network = Network::None;
    assert_eq!(status(check_role(&alone, &[offline])), 200);
}

#[test]
fn t1_limits_and_content() {
    let human = Actor::Human;
    let long = |n| "é".repeat(n);
    let at = card(Status::Review);
    assert_eq!(status(check_comment(&human, &at, &long(MAX_COMMENT))), 200);
    assert_eq!(status(check_comment(&human, &at, &long(MAX_COMMENT + 1))), 400);
    assert_eq!(status(check_comment(&human, &at, "  ")), 400);
    let new = |n| NewCard { description: long(n), ..new_card() };
    assert_eq!(status(check_create(&human, &new(MAX_DESCRIPTION), None, &[])), 200);
    assert_eq!(status(check_create(&human, &new(MAX_DESCRIPTION + 1), None, &[])), 400);
    let patch = CardPatch { description: Some(long(MAX_DESCRIPTION + 1)), ..empty_patch() };
    assert_eq!(status(check_edit(&human, &at, &patch, None, &[])), 400);
    for (options, expected) in [(1, 400), (2, 200), (5, 200), (6, 400)] {
        assert_eq!(status(check_ask(&human, &at, &new_request(options))), expected, "{options}");
    }
    let mut trial = new_request(0);
    trial.kind = RequestKind::Trial;
    trial.form.steps = vec!["try it".into()];
    assert_eq!(status(check_ask(&human, &at, &trial)), 200);
    trial.text = " ".into();
    assert_eq!(status(check_ask(&human, &at, &trial)), 400);
    assert_eq!(status(check_answer(&human, &request(), &answer("z"))), 400);
    let mut answered = request();
    answered.answered_at = Some(1);
    assert_eq!(status(check_answer(&human, &answered, &answer("a"))), 409);
    assert_eq!(status(check_withdraw(&human, &answered)), 409);
    let mut withdrawn = request();
    withdrawn.withdrawn_at = Some(1);
    assert_eq!(status(check_answer(&human, &withdrawn, &answer("a"))), 409);
}

#[test]
fn t1_take_refuses_a_done_card_and_a_self_review() {
    assert_eq!(status(check_take(&Actor::Human, &card(Status::Done))), 409);
    let mut reviewed = card(Status::Todo);
    reviewed.reviewer = Some("lead".into());
    assert_eq!(status(check_take(&Actor::Lead, &reviewed)), 400);
}

// ── 2 to 5. Moves ───────────────────────────────────────────────────────────

#[test]
fn t2_an_agent_hands_its_card_over() {
    let at = card(Status::InProgress);
    let effect = check_move(&worker(), &at, Status::Review, &facts()).unwrap();
    assert_eq!(effect, MoveEffect { new_entry: true, ..MoveEffect::default() });
    let review_run = agent("worker", CARD, RunKind::Review, HARNESS);
    assert_eq!(status(check_move(&review_run, &at, Status::Review, &facts())), 403);
    assert_eq!(status(check_move(&stranger(), &at, Status::Review, &facts())), 403);
    assert_eq!(status(check_move(&Actor::System, &at, Status::Review, &facts())), 403);
}

#[test]
fn t3_the_user_always_validates() {
    let mut busy = facts();
    busy.active_run = Some(RunKind::Work);
    busy.settings.delegation = false;
    busy.tip = Some("moved".into());
    for from in [Status::Backlog, Status::Todo, Status::InProgress, Status::Review] {
        let effect = check_move(&Actor::Human, &frozen(card(from)), Status::Done, &busy).unwrap();
        assert!(effect.validates && effect.thaws && effect.new_entry && !effect.delegated);
        assert!(effect.warning.unwrap().contains("work run"));
    }
    let calm = check_move(&Actor::Human, &card(Status::Review), Status::Done, &facts()).unwrap();
    assert_eq!(calm.warning, None);
    assert!(!calm.thaws && !calm.reopens);
}

#[test]
fn t3_what_the_other_moves_do() {
    let human = Actor::Human;
    let mv = |from, to| check_move(&human, &frozen(card(from)), to, &facts()).unwrap();
    for (from, to) in [(Status::Backlog, Status::Todo), (Status::InProgress, Status::Review)] {
        assert!(mv(from, to).new_entry, "{from:?} {to:?}");
        assert!(!mv(from, to).thaws);
    }
    for to in [Status::Backlog, Status::InProgress] {
        assert!(!mv(Status::Todo, to).new_entry, "{to:?}");
    }
    assert_eq!(mv(Status::Todo, Status::Todo), MoveEffect::default());
    assert_eq!(mv(Status::Done, Status::Done), MoveEffect::default());
    assert!(mv(Status::Done, Status::InProgress).reopens);
}

#[test]
fn t4_delegation_asks_for_each_condition() {
    let lead = Actor::Lead;
    let done = |card: &Card, facts: &MoveFacts| check_move(&lead, card, Status::Done, facts);
    let all_met = done(&approved(HARNESS), &facts()).unwrap();
    assert!(all_met.delegated && all_met.validates);

    type Break = fn(&mut Card, &mut MoveFacts);
    let conditions: [(&str, u16, Break); 11] = [
        ("delegation off", 403, |_, f| f.settings.delegation = false),
        ("not in review", 409, |c, _| c.status = Status::InProgress),
        ("not approved", 409, |c, _| c.review_state = None),
        ("approval not independent: no harness", 403, |c, _| c.reviewed_harness = None),
        ("the lead is the assignee", 403, |c, _| c.assignee = Some("lead".into())),
        ("the lead is the approver", 403, |c, _| c.reviewed_by = Some("lead".into())),
        ("frozen", 409, |c, _| *c = frozen(c.clone())),
        ("a run is active", 409, |_, f| f.active_run = Some(RunKind::Review)),
        ("the branch moved", 409, |_, f| f.tip = Some("def".into())),
        ("the branch is gone", 409, |_, f| f.tip = None),
        ("a sub-card is open", 409, |_, f| f.open_sub_cards = vec![OTHER_CARD]),
    ];
    for (what, expected, break_it) in conditions {
        let (mut card, mut facts) = (approved(HARNESS), facts());
        break_it(&mut card, &mut facts);
        assert_eq!(status(done(&card, &facts)), expected, "{what}");
    }

    let mut by_user = approved(HARNESS);
    by_user.reviewed_by = Some("user".into());
    by_user.reviewed_harness = None;
    assert!(done(&by_user, &facts()).unwrap().delegated);
}

#[test]
fn t4_the_rule_in_force_judges_the_approval() {
    // Approved by the author's own harness under `prefer`, then the user asks for `require`.
    let card = approved(HARNESS);
    let mut now = facts();
    now.author_harness = Some(HARNESS.into());
    let validate = |facts: &MoveFacts| status(check_move(&Actor::Lead, &card, Status::Done, facts));
    for rule in [CrossHarness::Off, CrossHarness::Prefer] {
        now.settings = settings(rule);
        assert_eq!(validate(&now), 200, "{rule:?}");
    }
    now.settings = settings(CrossHarness::Require);
    assert_eq!(validate(&now), 403);
    now.author_harness = Some(OTHER_HARNESS.into());
    assert_eq!(validate(&now), 200);
}

#[test]
fn t5_an_open_sub_card_holds_even_the_user() {
    let mut open = facts();
    open.open_sub_cards = vec![OTHER_CARD];
    let refusal = check_move(&Actor::Human, &approved(HARNESS), Status::Done, &open).unwrap_err();
    assert_eq!(refusal.status(), 409);
    assert!(refusal.message().contains("13"), "{refusal}");
}

// ── 6 to 10. Reviews, freezes, relaunch, claim ──────────────────────────────

#[test]
fn t6_verdicts() {
    let at = card(Status::Review);
    let review = |actor: &Actor, card: &Card, verdict, comment, author, rule| {
        status(check_review(actor, card, verdict, comment, author, &settings(rule)))
    };
    use CrossHarness::{Off, Prefer, Require};
    use Verdict::{Approve, Changes};
    for column in [Status::Backlog, Status::Todo, Status::InProgress, Status::Done] {
        assert_eq!(review(&qc(), &card(column), Approve, None, None, Prefer), 409);
    }
    let assignee = agent("worker", CARD, RunKind::Review, OTHER_HARNESS);
    assert_eq!(review(&assignee, &at, Approve, None, None, Prefer), 403);
    for comment in [None, Some(""), Some("  ")] {
        assert_eq!(review(&qc(), &at, Changes, comment, None, Prefer), 400);
    }
    assert_eq!(review(&qc(), &at, Changes, Some("fix it"), None, Prefer), 200);
    let long = "é".repeat(MAX_COMMENT + 1);
    assert_eq!(review(&qc(), &at, Approve, Some(&long), None, Prefer), 400);

    let author = Some(HARNESS);
    assert_eq!(review(&qc(), &at, Approve, None, author, Require), 403);
    let other = agent("qc", CARD, RunKind::Review, OTHER_HARNESS);
    assert_eq!(review(&other, &at, Approve, None, author, Require), 200);
    assert_eq!(review(&Actor::Human, &at, Approve, None, author, Require), 200);
    for rule in [Prefer, Off] {
        assert_eq!(review(&qc(), &at, Approve, None, author, rule), 200);
    }
    assert_eq!(review(&qc(), &approved(HARNESS), Approve, None, None, Prefer), 409);
}

#[test]
fn t7_independent() {
    let author = Some(HARNESS);
    for rule in [CrossHarness::Off, CrossHarness::Prefer, CrossHarness::Require] {
        assert!(independent(None, author, rule), "a human under {rule:?}");
        assert!(independent(Some(OTHER_HARNESS), author, rule), "another under {rule:?}");
        assert_eq!(
            independent(Some(HARNESS), author, rule),
            rule != CrossHarness::Require,
            "the same under {rule:?}"
        );
    }
}

#[test]
fn t8_freezes() {
    let at = card(Status::Todo);
    let check = |reason: &str, met| status(check_freeze(&Actor::Human, &at, &freeze(reason), met));
    assert_eq!(check("", false), 400);
    assert_eq!(check("   ", false), 400);
    assert_eq!(check(&"é".repeat(MAX_REASON), false), 200);
    assert_eq!(check(&"é".repeat(MAX_REASON + 1), false), 400);
    assert_eq!(check("waits", true), 409);
    assert_eq!(status(check_freeze(&stranger(), &at, &freeze("waits"), false)), 403);
    assert_eq!(status(check_unfreeze(&Actor::Human, &at)), 409);
}

#[test]
fn t9_relaunch() {
    let at = card(Status::InProgress);
    assert_eq!(status(check_relaunch(&worker(), &at, false)), 403);
    assert_eq!(status(check_relaunch(&Actor::Human, &at, true)), 409);
}

#[test]
fn t10_claims() {
    let worker = role("worker", Duty::Work);
    let qc = role("qc", Duty::Review);
    let columns = [Status::Backlog, Status::Todo, Status::InProgress, Status::Review, Status::Done];
    for column in columns {
        let work = matches!(column, Status::Todo | Status::InProgress);
        let expect = |ok| if ok { 200 } else { 409 };
        let at = card(column);
        let claim = |kind, role| status(check_claim(&at, kind, role));
        assert_eq!(claim(RunKind::Work, Some(&worker)), expect(work), "{column:?}");
        assert_eq!(claim(RunKind::Review, Some(&qc)), expect(column == Status::Review));
        assert_eq!(claim(RunKind::Merge, None), expect(column == Status::Done), "{column:?}");
    }
    let todo = card(Status::Todo);
    let claim = |card: &Card, role| status(check_claim(card, RunKind::Work, role));
    assert_eq!(claim(&frozen(todo.clone()), Some(&worker)), 409);
    assert_eq!(claim(&archived(todo.clone()), Some(&worker)), 409);
    let mut idle = worker.clone();
    idle.active = false;
    assert_eq!(claim(&todo, Some(&idle)), 409);
    assert_eq!(claim(&todo, Some(&qc)), 409, "a work claim by a review role");
    assert_eq!(claim(&todo, None), 409);
    assert_eq!(status(check_claim(&card(Status::Done), RunKind::Merge, Some(&worker))), 409);
    assert_eq!(status(check_claim(&approved(HARNESS), RunKind::Review, Some(&qc))), 409);
    let mut merged = card(Status::Done);
    merged.merged_at = Some(1);
    assert_eq!(status(check_claim(&merged, RunKind::Merge, None)), 409);
}

// ── 11 to 13. Causes, serialization, settings ───────────────────────────────

/// The variants serde knows for `T`, read from its refusal of one it does not.
fn variants<T: DeserializeOwned + std::fmt::Debug>(unknown: &str) -> Vec<String> {
    let refusal = serde_json::from_str::<T>(unknown).unwrap_err().to_string();
    let expected = refusal.split_once("expected").expect("serde lists the variants").1;
    expected.split('`').skip(1).step_by(2).map(String::from).collect()
}

#[test]
fn t11_causes() {
    use CauseClass::{Agent, HarnessWide, Machine, Ok as Fine, Operator};
    use EndCause::*;
    use Outcome::{Failed, Stopped, Succeeded};
    let table = [
        (Delivered, Succeeded, Fine),
        (Asked, Succeeded, Fine),
        (Merged, Succeeded, Fine),
        (NothingToMerge, Succeeded, Fine),
        (PullRequestOpened, Succeeded, Fine),
        (HarnessAuth, Failed, HarnessWide),
        (HarnessLimit, Failed, HarnessWide),
        (HarnessError, Failed, Machine),
        (SandboxUnavailable, Failed, Machine),
        (Workspace, Failed, Machine),
        (Launch, Failed, Machine),
        (Timeout, Failed, Machine),
        (MainMoved, Failed, Machine),
        (Internal, Failed, Machine),
        (NoDelivery, Failed, Agent),
        (Blocked, Failed, Agent),
        (RebaseConflict, Failed, Agent),
        (VerifyFailed, Failed, Agent),
        (DirtyWorktree, Failed, Agent),
        (ShaMismatch, Failed, Agent),
        (PullRequestClosed, Failed, Agent),
        (ByHuman, Stopped, Operator),
        (Recalled, Stopped, Operator),
        (ServerShutdown, Stopped, Machine),
        (Frozen, Stopped, Machine),
        (ForgeUnavailable, Stopped, Machine),
    ];
    assert_eq!(table.len(), variants::<EndCause>("\"?\"").len());
    for (cause, outcome, class) in table {
        assert_eq!((cause.outcome(), cause.class()), (outcome, class), "{cause:?}");
    }
    let uncounted: Vec<_> = table.iter().map(|row| row.0).filter(|c| !c.counted()).collect();
    assert_eq!(uncounted, [HarnessAuth, HarnessLimit, ServerShutdown, Frozen, ForgeUnavailable]);
}

fn snake_case(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

#[track_caller]
fn round_trips<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>() {
    for name in variants::<T>("\"?\"") {
        assert!(snake_case(&name), "{name}");
        let json = format!("\"{name}\"");
        let value: T = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&value).unwrap(), json);
    }
}

fn whys() -> Vec<Why> {
    let (kind, cause, who) = (RunKind::Work, EndCause::Timeout, String::from("x"));
    vec![
        Why::WillLaunch { kind, role: Some(who.clone()), instance: Some(1) },
        Why::Backlog,
        Why::Proposal,
        Why::Paused,
        Why::Merged { sha: who.clone() },
        Why::NothingToMerge,
        Why::Frozen {
            by: who.clone(),
            reason: who.clone(),
            until_cards: vec![1],
            until_request: None,
        },
        Why::Running { run: 1, kind, who: who.clone(), since: 2 },
        Why::AwaitingAnswer { request: 1 },
        Why::NoAssignee,
        Why::AssigneeActs { who: who.clone() },
        Why::RoleUnknown { role: who.clone() },
        Why::RoleInactive { role: who.clone() },
        Why::NoReviewer,
        Why::NoIndependentReviewer { author_harness: who.clone() },
        Why::ReviewerActs { who: who.clone() },
        Why::HarnessUnavailable { harness: who.clone(), reason: None, detail: who.clone() },
        Why::HarnessSuspended { harness: who.clone(), cause, since: 1, next_trial_at: 2 },
        Why::SandboxUnavailable { detail: who.clone() },
        Why::NetworkRule { role: who.clone(), harness: who.clone() },
        Why::RoleAtCap { role: who.clone(), cap: 2 },
        Why::BoardAtCap { cap: 3, ahead: vec![1] },
        Why::RetryScheduled { at: 1, after: cause },
        Why::AlreadyRan { run: 1, cause },
        Why::ReworkCapReached { rounds: 3 },
        Why::AwaitingValidation { approved_by: who.clone(), delegation: true },
        Why::MergeQueued { behind: 1 },
        Why::ProjectNotReady { detail: who.clone() },
        Why::AwaitingPullRequest { url: who, detail: None },
    ]
}

#[test]
fn t12_serialization_and_labels() {
    round_trips::<Status>();
    round_trips::<Priority>();
    round_trips::<ReviewState>();
    round_trips::<Verdict>();
    round_trips::<Duty>();
    round_trips::<Network>();
    round_trips::<SandboxMode>();
    round_trips::<RunKind>();
    round_trips::<Outcome>();
    round_trips::<CauseClass>();
    round_trips::<EndCause>();
    round_trips::<Proposal>();
    round_trips::<RequestKind>();
    round_trips::<CrossHarness>();
    round_trips::<wzdr_core::notice::NoticeKind>();
    assert_eq!(serde_json::to_string(&Status::InProgress).unwrap(), "\"in_progress\"");

    let actors = [
        (Actor::Human, "human", "user"),
        (Actor::Lead, "lead", "lead"),
        (Actor::System, "system", "system"),
        (worker(), "agent", "worker-2"),
    ];
    assert_eq!(actors.len(), variants::<Actor>(r#"{"type":"?"}"#).len());
    for (actor, tag, label) in actors {
        let json = serde_json::to_value(&actor).unwrap();
        assert_eq!(json["type"], tag);
        assert_eq!(serde_json::from_value::<Actor>(json).unwrap(), actor);
        assert_eq!(actor.label(), label);
    }

    let mut codes = Vec::new();
    for why in whys() {
        let json = serde_json::to_value(&why).unwrap();
        codes.push(json["code"].as_str().unwrap().to_owned());
        assert_eq!(serde_json::from_value::<Why>(json).unwrap(), why);
    }
    assert!(codes.iter().all(|c| snake_case(c)), "{codes:?}");
    assert_eq!(codes, variants::<Why>(r#"{"code":"?"}"#));
}

/// The rows the first migration writes (plan §6.2).
const SEED: [(&str, &str); 7] = [
    ("delegation", "on"),
    ("review.cross_harness", "prefer"),
    ("dispatcher.max_runs", "3"),
    ("dispatcher.paused", "off"),
    ("run.max_secs", "10800"),
    ("merge.verify_max_secs", "3600"),
    ("runs.keep_days", "30"),
];

#[test]
fn t13_settings() {
    let pairs = |rows: &[(&str, &str)]| -> Vec<(String, String)> {
        rows.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect()
    };
    let seeded = Settings::from_pairs(&pairs(&SEED)).unwrap();
    assert_eq!(seeded, Settings::default());
    assert_eq!(
        seeded,
        Settings {
            delegation: true,
            cross_harness: CrossHarness::Prefer,
            max_runs: 3,
            paused: false,
            run_max_secs: 3 * 60 * 60,
            verify_max_secs: 60 * 60,
            keep_days: 30,
            lead_project: None,
            ui_language: None,
            ui_theme: None,
            ui_location: None,
        }
    );
    // Each key changes what it names.
    let other = [
        ("delegation", "off"),
        ("review.cross_harness", "require"),
        ("dispatcher.max_runs", "1"),
        ("dispatcher.paused", "on"),
        ("run.max_secs", "2"),
        ("merge.verify_max_secs", "4"),
        ("runs.keep_days", "5"),
        ("lead.project", "demo"),
        ("ui.language", "fr"),
        ("ui.theme", "dark"),
        ("ui.location", "48.85,2.35"),
    ];
    assert_eq!(other.map(|(k, _)| k).as_slice(), Settings::KEYS);
    assert_eq!(
        Settings::from_pairs(&pairs(&other)).unwrap(),
        Settings {
            delegation: false,
            cross_harness: CrossHarness::Require,
            max_runs: 1,
            paused: true,
            run_max_secs: 2,
            verify_max_secs: 4,
            keep_days: 5,
            lead_project: Some("demo".into()),
            ui_language: Some("fr".into()),
            ui_theme: Some("dark".into()),
            ui_location: Some("48.85,2.35".into()),
        }
    );
    assert_eq!(Settings::check_value("lead.project", ""), Ok(()));
    for value in ["", "auto", "light", "dark"] {
        assert_eq!(Settings::check_value("ui.theme", value), Ok(()), "{value}");
    }
    for value in ["", "48.85,2.35", "-33.9,151.2", "0,-180", "90,180"] {
        assert_eq!(Settings::check_value("ui.location", value), Ok(()), "{value}");
    }
    for value in ["", "en", "fr"] {
        assert_eq!(Settings::check_value("ui.language", value), Ok(()), "{value}");
    }
    for (key, value) in [
        ("unknown", "on"),
        ("delegation", "true"),
        ("review.cross_harness", "always"),
        ("dispatcher.max_runs", "0"),
        ("run.max_secs", "-1"),
        ("runs.keep_days", "many"),
        ("ui.language", "de"),
        ("ui.theme", "blue"),
        ("ui.location", "91,0"),
        ("ui.location", "a,b"),
        ("ui.location", "48.85"),
    ] {
        assert_eq!(status(Settings::check_value(key, value)), 400, "{key}={value}");
        assert_eq!(status(Settings::from_pairs(&pairs(&[(key, value)]))), 400, "{key}={value}");
    }
}

// ── C18: the answer, the mark applied, the gesture ──────────────────────────

fn request_with_fields() -> Request {
    let mut request = request();
    request.form.fields = vec![
        field("note", FieldKind::Text, false),
        field("width", FieldKind::Number { unit: Some("mm".into()) }, true),
        field("sure", FieldKind::Check, false),
        field("colour", FieldKind::Choice { options: vec!["red".into(), "blue".into()] }, false),
    ];
    request
}

fn with_value(mut answer: RequestAnswer, key: &str, value: FieldValue) -> RequestAnswer {
    answer.values.insert(key.into(), value);
    answer
}

#[test]
fn t4_a_decision_is_answered_by_one_of_its_options_or_none_and_words() {
    let human = Actor::Human;
    let at = request();
    // No choice: refused, with words or without.
    let missing =
        RequestAnswer { choice: None, values: Default::default(), text: Some("b".into()) };
    assert_eq!(status(check_answer(&human, &at, &missing)), 400);
    assert_eq!(status(check_answer(&human, &at, &RequestAnswer { text: None, ..missing })), 400);
    // `none` needs words.
    assert_eq!(status(check_answer(&human, &at, &answer("none"))), 400);
    assert_eq!(status(check_answer(&human, &at, &with_text(answer("none"), "neither"))), 200);
    assert_eq!(status(check_answer(&human, &at, &answer("a"))), 200);
    assert_eq!(status(check_answer(&human, &at, &answer("zzz"))), 400);
    // A decision of I1 that kept no option takes any choice, null included.
    let mut old = request();
    old.form.options.clear();
    let nothing = RequestAnswer { choice: None, values: Default::default(), text: None };
    assert_eq!(status(check_answer(&human, &old, &nothing)), 200);
    assert_eq!(status(check_answer(&human, &old, &answer("whatever"))), 200);
}

#[test]
fn t4_the_values_of_an_answer_name_fields_of_the_request_and_fit_their_type() {
    let human = Actor::Human;
    let at = request_with_fields();
    let width = |n| with_value(answer("a"), "width", FieldValue::Number(n));
    assert_eq!(status(check_answer(&human, &at, &width(12.0))), 200);
    // A key the form does not have is refused, not ignored (GC23).
    let unknown = with_value(width(12.0), "nope", FieldValue::Text("x".into()));
    assert_eq!(status(check_answer(&human, &at, &unknown)), 400);
    // A number for a `text` field.
    let wrong = with_value(width(12.0), "note", FieldValue::Number(3.0));
    assert_eq!(status(check_answer(&human, &at, &wrong)), 400);
    let wrong = with_value(width(12.0), "sure", FieldValue::Text("yes".into()));
    assert_eq!(status(check_answer(&human, &at, &wrong)), 400);
    let ticked = with_value(width(12.0), "sure", FieldValue::Check(false));
    assert_eq!(status(check_answer(&human, &at, &ticked)), 200);
    // A choice field takes one of its options.
    let pick = |c: &str| with_value(width(12.0), "colour", FieldValue::Text(c.into()));
    assert_eq!(status(check_answer(&human, &at, &pick("blue"))), 200);
    assert_eq!(status(check_answer(&human, &at, &pick("green"))), 400);
    // A required field is missing: refused, and it passes when the choice is `none`.
    assert_eq!(status(check_answer(&human, &at, &answer("a"))), 400);
    assert_eq!(status(check_answer(&human, &at, &with_text(answer("none"), "no"))), 200);
}

#[test]
fn t5_a_trial_is_answered_by_passed_or_failed_a_validation_by_approved_or_changes() {
    let human = Actor::Human;
    let mut trial = request();
    trial.kind = RequestKind::Trial;
    trial.form = RequestForm::default();
    assert_eq!(status(check_answer(&human, &trial, &answer("passed"))), 200);
    assert_eq!(status(check_answer(&human, &trial, &answer("failed"))), 400);
    assert_eq!(status(check_answer(&human, &trial, &with_text(answer("failed"), "it broke"))), 200);
    assert_eq!(status(check_answer(&human, &trial, &answer("approved"))), 400);
    let mut validation = trial;
    validation.kind = RequestKind::Validation;
    assert_eq!(status(check_answer(&human, &validation, &answer("approved"))), 200);
    assert_eq!(status(check_answer(&human, &validation, &answer("changes"))), 400);
    assert_eq!(status(check_answer(&human, &validation, &answer("passed"))), 400);
    assert_eq!(verdicts(RequestKind::Trial), ["passed", "failed"]);
    assert_eq!(verdicts(RequestKind::Validation), ["approved", "changes"]);
    assert!(verdicts(RequestKind::Decision).is_empty());
}

#[test]
fn t6_check_applied() {
    let mut answered = request();
    answered.answered_at = Some(1);
    let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), 200), (stranger(), 403)];
    row(&rows, |a| check_applied(a, &answered));
    // Open, withdrawn and already applied are refused as a state, after the actor.
    assert_eq!(status(check_applied(&Actor::Human, &request())), 409);
    let mut withdrawn = request();
    withdrawn.withdrawn_at = Some(1);
    assert_eq!(status(check_applied(&Actor::Human, &withdrawn)), 409);
    let mut applied = answered.clone();
    applied.applied_at = Some(2);
    assert_eq!(status(check_applied(&Actor::Human, &applied)), 409);
    assert_eq!(status(check_applied(&stranger(), &request())), 403);
    // A withdrawn request that was answered first is still never « to apply ».
    let mut both = answered;
    both.withdrawn_at = Some(3);
    assert_eq!(status(check_applied(&Actor::Human, &both)), 409);
}

#[test]
fn t7_check_gesture() {
    let new = NewGesture {
        title: "Install it".into(),
        description: "apt install it".into(),
        freeze: true,
    };
    let at = card(Status::InProgress);
    let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), 200), (stranger(), 403)];
    row(&rows, |a| check_gesture(a, &at, &new));
    row(&[(Actor::System, 403)], |a| check_gesture(a, &at, &new));
    let mut archived = card(Status::Todo);
    archived.archived_at = Some(1);
    assert_eq!(status(check_gesture(&Actor::Human, &archived, &new)), 409);
    let blank = |title: &str, description: &str| NewGesture {
        title: title.into(),
        description: description.into(),
        freeze: false,
    };
    assert_eq!(status(check_gesture(&worker(), &at, &blank(" ", "x"))), 400);
    assert_eq!(
        status(check_gesture(&worker(), &at, &blank(&"t".repeat(MAX_QUESTION + 1), "x"))),
        400
    );
    assert_eq!(status(check_gesture(&worker(), &at, &blank(&"t".repeat(MAX_QUESTION), "x"))), 200);
    assert_eq!(status(check_gesture(&worker(), &at, &blank("t", " "))), 400);
    assert_eq!(
        status(check_gesture(&worker(), &at, &blank("t", &"d".repeat(MAX_DESCRIPTION + 1)))),
        400
    );
    // The gesture is the one card an agent creates that is not a proposal; `check_create` is untouched.
    let plain = NewCard { title: "A gesture".into(), assignee: Some("user".into()), ..new_card() };
    assert_eq!(status(check_create(&worker(), &plain, None, &roles())), 403);
}

#[test]
fn t19_who_may_validate_a_table() {
    let rule = |card: &Card, author: Option<&str>, s: &Settings| {
        status(lead_may_validate(card, author, s))
    };
    let on = Settings::default();
    let author = Some(OTHER_HARNESS);
    // A review role of another harness, delegation on: accepted.
    assert_eq!(rule(&approved(HARNESS), author, &on), 200);
    // Delegation off.
    let off = Settings { delegation: false, ..Settings::default() };
    assert_eq!(rule(&approved(HARNESS), author, &off), 403);
    // The lead is the assignee, or the approver.
    let mut assigned = approved(HARNESS);
    assigned.assignee = Some("lead".into());
    assert_eq!(rule(&assigned, author, &on), 403);
    let mut by_lead = approved(HARNESS);
    by_lead.reviewed_by = Some("lead".into());
    assert_eq!(rule(&by_lead, author, &on), 403);
    // Not reviewed: 409, and the sentence of the state, not the one of independence.
    let mut unreviewed = approved(HARNESS);
    unreviewed.review_state = None;
    unreviewed.reviewed_by = None;
    unreviewed.reviewed_harness = None;
    let refusal = lead_may_validate(&unreviewed, author, &on).unwrap_err();
    assert_eq!(refusal.status(), 409);
    assert!(refusal.to_string().contains("is not approved in `review`"), "{refusal}");
    assert!(!refusal.to_string().contains("independent"), "{refusal}");
    // `require` after an approval by the author's own harness.
    let require = settings(CrossHarness::Require);
    assert_eq!(rule(&approved(OTHER_HARNESS), author, &require), 403);
    // The user's approval under `require`.
    let mut by_user = approved(HARNESS);
    by_user.reviewed_by = Some("user".into());
    by_user.reviewed_harness = None;
    assert_eq!(rule(&by_user, author, &require), 200);

    // Through `check_move`, the seven refusals of I1 in I1's order: the first of two broken
    // conditions answers.
    let done = |card: &Card, facts: &MoveFacts| check_move(&Actor::Lead, card, Status::Done, facts);
    let mut both = approved(HARNESS);
    both.assignee = Some("lead".into());
    both.review_state = None;
    assert_eq!(status(done(&both, &facts())), 403);
    let mut unreviewed_and_frozen = frozen(unreviewed.clone());
    unreviewed_and_frozen.review_state = None;
    let refusal = done(&unreviewed_and_frozen, &facts()).unwrap_err();
    assert!(refusal.to_string().contains("is not approved"), "{refusal}");
}

#[test]
fn t9_the_notepad_is_the_user_s_and_the_lead_s() {
    let rows = [(Actor::Human, 200), (Actor::Lead, 200), (worker(), 403), (qc(), 403)];
    row(&rows, |a| check_note(a, "buy milk"));
    row(&rows, check_notes);
    for text in ["", "  \n "] {
        assert_eq!(status(check_note(&Actor::Human, text)), 400, "{text:?}");
    }
    assert_eq!(status(check_note(&Actor::Human, &"x".repeat(MAX_NOTE))), 200);
    assert_eq!(status(check_note(&Actor::Human, &"x".repeat(MAX_NOTE + 1))), 400);
    let rows = [(Actor::Human, 200), (Actor::Lead, 403), (worker(), 403)];
    row(&rows, check_read_mentions);
}
