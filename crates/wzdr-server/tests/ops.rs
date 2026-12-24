//! The operations routes (plan I4 §8, §13.1): six that only the user and the lead read, each judged
//! before the engine is asked anything (GC33), and the journal's filters.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::Value;
use support::{TestServer, create_project};
use wzdr_core::model::{Actor, CardId, EndCause, NewCard, RunKind, Status, Timestamp, Usage};
use wzdr_core::ops::{QuotaReading, QuotaSource};
use wzdr_core::snapshot::Launch;
use wzdr_server::now;
use wzdr_store::RunEnding;

const SIX: [&str; 6] = [
    "/api/ops/harnesses",
    "/api/ops/incidents",
    "/api/ops/consumption",
    "/api/ops/performance",
    "/api/ops/diagnostic",
    "/api/config",
];

fn todo(srv: &TestServer, title: &str, at: Timestamp) -> CardId {
    let card = NewCard {
        project: "demo".into(),
        title: title.into(),
        description: String::new(),
        status: Some(Status::Todo),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    srv.store.create_card(&Actor::Human, &card, at).unwrap().id
}

fn launch(srv: &TestServer, card: CardId, kind: RunKind, at: Timestamp) -> wzdr_store::Claimed {
    let (role, instance, harness) = match kind {
        RunKind::Merge => (None, None, None),
        _ => (Some("worker".to_owned()), Some(1), Some("claude-code".to_owned())),
    };
    let launch = Launch {
        card,
        kind,
        role,
        instance,
        harness,
        entry_seq: srv.store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    srv.store.claim_run(&launch, at).unwrap()
}

fn end(srv: &TestServer, run: i64, cause: EndCause, usage: Usage, at: Timestamp) {
    let ending =
        RunEnding { cause, note: None, verify: None, reset_at: None, head_sha: None, usage };
    srv.store.end_run(run, &ending, at).unwrap();
}

fn usage(input: u64, cost: Option<f64>) -> Usage {
    Usage { input_tokens: input, cost_usd: cost, ..Usage::default() }
}

/// A run of `harness` ended `cause` at `at`, tokens and cost as given.
fn spent(srv: &TestServer, card: CardId, cause: EndCause, used: Usage, at: Timestamp) -> i64 {
    let run = launch(srv, card, RunKind::Work, at).run.id;
    end(srv, run, cause, used, at + 1);
    run
}

fn get(srv: &TestServer, token: &str, path: &str) -> support::HttpReply {
    srv.http("GET", path, Some(token), None)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t01_the_six_are_the_users_and_the_leads_and_an_agent_asks_nothing_of_the_engine() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let at = now();
    let card = todo(&srv, "work", at);
    let agent = launch(&srv, card, RunKind::Work, at + 1).token;

    // The refusals first: every counter of the engine is still 0 after all six.
    for path in SIX {
        let reply = get(&srv, &agent, path);
        assert_eq!(reply.status, 403, "{path}: {}", reply.body);
        assert_eq!(srv.http("GET", path, None, None).status, 401, "{path}");
    }
    assert_eq!(
        srv.engine.ops_calls(),
        support::OpsCalls::default(),
        "a refused token asks nothing"
    );

    for (who, token) in [("user", srv.user_token.clone()), ("lead", srv.lead_token.clone())] {
        for path in SIX {
            let reply = get(&srv, &token, path);
            assert_eq!(reply.status, 200, "{who} {path}: {}", reply.body);
        }
    }
    let calls = srv.engine.ops_calls();
    assert!(calls.snapshot > 0 && calls.status > 0 && calls.harness_caps > 0, "{calls:?}");
    assert!(calls.diag_facts > 0 && calls.config > 0, "{calls:?}");
}

fn kinds(page: &Value) -> Vec<String> {
    let of = |incident: &Value| incident["kind"].as_str().unwrap().to_owned();
    page["open"].as_array().unwrap().iter().map(of).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t02_an_incident_is_open_while_its_cause_holds() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();
    let at = now() - 60_000;
    let quiet = get(&srv, &u, "/api/ops/incidents").json();
    assert_eq!(kinds(&quiet), Vec::<String>::new(), "{quiet}");

    // A card whose run failed for good, and a harness that said it was out of allowance.
    let failed = todo(&srv, "failed", at);
    let lost = spent(&srv, failed, EndCause::NoDelivery, usage(1, None), at + 10);
    let limited = todo(&srv, "limited", at);
    spent(&srv, limited, EndCause::HarnessLimit, usage(1, None), at + 20);

    let page = get(&srv, &u, "/api/ops/incidents").json();
    assert_eq!(kinds(&page), ["run_failed", "limit_reached"], "{page}");
    let first = &page["open"][0];
    assert_eq!((first["card"].as_i64(), first["run"].as_i64()), (Some(failed), Some(lost)));
    assert_eq!(page["open"][1]["harness"], "claude-code");
    assert!(!page["recent"].as_array().unwrap().is_empty(), "the failed run is a past one too");

    // Relaunched, the card is no longer waiting for somebody; the harness is still held.
    srv.store.relaunch_card(&Actor::Human, failed, at + 30).unwrap();
    let page = get(&srv, &u, "/api/ops/incidents").json();
    assert_eq!(kinds(&page), ["limit_reached"], "{page}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t03_consumption_and_performance_take_their_periods() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();
    let at = now() - 3_600_000;
    let card = todo(&srv, "work", at);
    // Two runs of the week, one with a cost, and one of a month ago.
    spent(&srv, card, EndCause::Delivered, usage(100, Some(0.5)), at);
    spent(&srv, card, EndCause::Delivered, usage(50, None), at + 10);
    spent(&srv, card, EndCause::Delivered, usage(7, Some(1.0)), at - 20 * 86_400_000);
    let reading = QuotaReading {
        name: "five_hour".into(),
        label: None,
        used: Some(0.25),
        reset_at: None,
        status: Some("allowed".into()),
    };
    srv.store.record_quota("claude-code", &reading, QuotaSource::Status, at).unwrap();

    let week = get(&srv, &u, "/api/ops/consumption?days=7").json();
    let harness = &week["harnesses"][0];
    assert_eq!(harness["harness"], "claude-code");
    assert_eq!(harness["total"]["runs"], 2, "{week}");
    assert_eq!(harness["total"]["input_tokens"], 150);
    assert_eq!(harness["total"]["cost_usd"], 0.5, "only where it was given");
    assert_eq!(harness["total"]["runs_without_cost"], 1);
    assert_eq!(harness["windows"][0]["name"], "five_hour", "the windows recorded");
    assert_eq!(week["truncated"], false);
    let month = get(&srv, &u, "/api/ops/consumption?days=30").json();
    assert_eq!(month["harnesses"][0]["total"]["runs"], 3);
    assert_eq!(get(&srv, &u, "/api/ops/consumption").json()["harnesses"][0]["total"]["runs"], 2);

    let refused = get(&srv, &u, "/api/ops/consumption?days=2");
    assert_eq!(refused.status, 400, "{}", refused.body);
    let said = refused.json()["error"]["message"].as_str().unwrap().to_owned();
    assert!(said.contains("1, 7, 30"), "{said}");
    assert_eq!(get(&srv, &u, "/api/ops/performance?days=1").status, 400);

    // A card merged in the period: one cycle, from its first work run to the merge.
    let merged = todo(&srv, "merged", at);
    let work = spent(&srv, merged, EndCause::Delivered, usage(1, None), at + 100);
    assert!(work > 0, "the card's first work run");
    srv.store
        .move_card(&Actor::Human, merged, Status::Done, None, Some("abc"), at + 2_000)
        .unwrap();
    let merge = launch(&srv, merged, RunKind::Merge, at + 3_000).run.id;
    srv.store.mark_merged(merge, merged, "abc", &[], at + 4_000).unwrap();
    end(&srv, merge, EndCause::Merged, Usage::default(), at + 4_001);
    let perf = get(&srv, &u, "/api/ops/performance?days=30").json();
    assert_eq!(perf["cycle"]["count"], 1, "{perf}");
    assert_eq!(perf["cycle"]["max_secs"], 3, "{perf}");
    assert_eq!(perf["truncated"], false);
    assert_eq!(get(&srv, &u, "/api/ops/performance").json()["cycle"]["count"], 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t04_the_configuration_holds_no_token() {
    let srv = TestServer::start().await;
    let u = srv.user_token.clone();
    let reply = get(&srv, &u, "/api/config");
    assert_eq!(reply.status, 200, "{}", reply.body);
    let page = reply.json();
    assert_eq!(page["path"], "home/config.toml");
    let initial = serde_json::to_value(wzdr_core::config::Config::initial()).unwrap();
    assert_eq!(page["config"], initial);
    for token in [&srv.user_token, &srv.lead_token] {
        assert!(!reply.body.contains(token.as_str()), "a token of the server is in the answer");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t05_the_journal_is_read_backwards_through_its_filters() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();
    let at = now();
    let (one, two) = (todo(&srv, "one", at), todo(&srv, "two", at + 1));
    srv.store.comment(&Actor::Human, one, "hello", at + 2).unwrap();
    srv.store.comment(&Actor::Lead, two, "hi", at + 3).unwrap();

    let ids = |page: &support::HttpReply| -> Vec<i64> {
        page.json().as_array().unwrap().iter().map(|e| e["id"].as_i64().unwrap()).collect()
    };
    let today = get(&srv, &u, "/api/events?after=0");
    let ascending = ids(&today);
    assert!(ascending.windows(2).all(|w| w[0] < w[1]), "{ascending:?}");

    let family = get(&srv, &u, &format!("/api/events?kind=card.&card={one}"));
    assert_eq!(family.status, 200, "{}", family.body);
    let found = ids(&family);
    assert!(!found.is_empty() && found.windows(2).all(|w| w[0] > w[1]), "newest first: {found:?}");
    let every = family.json();
    assert!(
        every
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["card_id"] == one && e["kind"].as_str().unwrap().starts_with("card."))
    );
    // `card.` is a family, not a prefix of `cards`: and a whole kind matches itself alone.
    let comments = get(&srv, &u, "/api/events?kind=card.commented");
    assert!(ids(&comments).len() == 2, "{}", comments.body);
    let by_lead = get(&srv, &u, "/api/events?actor=lead");
    assert!(ids(&by_lead).iter().all(|id| ascending.contains(id)) && !ids(&by_lead).is_empty());

    // `before` pages: the newest two, then what is before the last of them.
    let page = get(&srv, &u, "/api/events?kind=card.&limit=2");
    let first = ids(&page);
    assert_eq!(first.len(), 2);
    let older = get(&srv, &u, &format!("/api/events?kind=card.&limit=2&before={}", first[1]));
    let second = ids(&older);
    assert!(!second.is_empty() && second.iter().all(|id| *id < first[1]), "{second:?}");

    let project = get(&srv, &u, "/api/events?project=demo");
    assert_eq!(project.status, 200);
    assert!(!ids(&project).is_empty());
    let unknown = get(&srv, &u, "/api/events?project=nowhere");
    assert_eq!(unknown.status, 404, "{}", unknown.body);

    for beside in ["tail=3", "after=1"] {
        let both = get(&srv, &u, &format!("/api/events?kind=card.&{beside}"));
        assert_eq!(both.status, 400, "{beside}: {}", both.body);
        let said = both.json()["error"]["message"].as_str().unwrap().to_owned();
        assert!(said.contains("two ways to read the journal: give one"), "{said}");
    }
    // The answers of today are unchanged: ascending after a cursor, the last n with `tail`.
    let tail = ids(&get(&srv, &u, "/api/events?tail=2"));
    assert_eq!(tail, ascending[ascending.len() - 2..]);

    // Families come from the whole journal, sorted, dotted, and without duplicates.
    let fams = get(&srv, &u, "/api/events/families");
    assert_eq!(fams.status, 200, "{}", fams.body);
    let list: Vec<String> =
        fams.json().as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    assert!(list.contains(&"card.".to_owned()), "{list:?}");
    let mut sorted = list.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(list, sorted, "{list:?}");
}
