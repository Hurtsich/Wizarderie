//! The ten hostile scenarios of the review focus of increment I2 (`docs/plans/I2.md`, §18), S10 to
//! S19, played by `make e2e` on the release binary: `wzdr serve`, the real sandbox, the merge queue,
//! and the fake agent in place of a model. They follow the nine of `e2e_scenarios.rs`.
//!
//! What stands in for what the fake agent cannot do, and each test says where:
//! - **an agent's own hands** are a `post-commit` hook the test puts in the repository: the fake
//!   agent's `git commit` runs it inside the run's sandbox, with the run's environment. It leaves the
//!   run's token where the test reads it, and asks what the fake script cannot — a request or a
//!   gesture **without** a freeze (S12, S13);
//! - **the user's hand on the page** is the body the page posts, sent with the user's token (the page
//!   itself is `app/e2e/human.spec.ts`, for S10, S13, S17 and S19);
//! - **a month that passes** and **a database of the first increment** are the test's, with SQLite
//!   (S12, S18);
//! - **a machine with no sandbox** is a server started with no sandbox program on its `PATH` (S13).
//!
//! What a scenario showed and what it cannot play are the findings of `docs/plans/i2/acceptance.md`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::{Ran, Rig, git, sandbox, wait};
use wzdr_core::home::ANSWERS_DAYS;

const WORK: &[&str] = &["--reviewer", "qc", "--status", "todo"];
/// Reviewed by the test, as the user.
const BY_HAND: &[&str] = &["--reviewer", "user", "--status", "todo"];
const DAY_MS: i64 = 86_400_000;

/// A decision with its form, on one line: the fake agent's script holds it after `ask-form`, and the
/// command line takes it as a `--source`. One field is a number and must be filled.
const DECISION: &str = r#"{"kind":"decision","text":"Which width for the glyph?","form":{"context":"The glyph is cut at 11 mm today.","options":[{"id":"keep","label":"Keep 11 mm","implies":"nothing changes","pros":["no reprint"],"cons":["still hard to read"],"recommended":false},{"id":"wider","label":"Go to 12 mm","implies":"the tiles are printed again","pros":["reads at arm's length"],"cons":["three hours of printing"],"recommended":true}],"why":"The reprint is cheap and the complaint came twice.","fields":[{"id":"copies","label":"How many copies","kind":{"type":"number"},"required":true},{"id":"by_when","label":"Needed by","kind":{"type":"text"},"required":false}]}}"#;

/// A board whose worker and reviewer are the fake agent, sandboxed as the seeded roles say; `None`
/// where no sandbox runs.
fn board() -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let rig = Rig::with_project();
    fake_roles(&rig);
    Some(rig)
}

fn fake_roles(rig: &Rig) {
    for role in ["worker", "qc"] {
        rig.run(&["role", "set", role, "--harness", "fake"]).ok();
    }
}

/// A card of the worker whose description is `script`; `more` are flags of `card create`.
fn card(rig: &Rig, title: &str, script: &str, more: &[&str]) -> i64 {
    let description = format!("fake:\n{script}\n");
    let mut args =
        vec!["--json", "card", "create", title, "-d", &description, "--assignee", "worker"];
    args.extend(more);
    rig.run(&args).json()["id"].as_i64().unwrap()
}

/// A card nobody works on, in the backlog.
fn plain(rig: &Rig, title: &str) -> i64 {
    rig.run(&["--json", "card", "create", title]).json()["id"].as_i64().unwrap()
}

/// The card, once `met`.
fn until(rig: &Rig, id: i64, what: &str, met: impl Fn(&Value) -> bool) -> Value {
    wait(what, || Some(rig.card(id)).filter(&met))
}

fn in_review(rig: &Rig, id: i64) -> Value {
    until(rig, id, "the card in review", |card| card["status"] == "review")
}

/// The card approved, and the run that read it over: the lead validates no card that has a run.
fn approved(rig: &Rig, id: i64) -> Value {
    let card = until(rig, id, "the approval", |card| {
        card["status"] == "review" && card["review_state"] == "approved"
    });
    wait("the end of the review", || {
        runs(rig, id).iter().all(|run| !run["ended_at"].is_null()).then_some(())
    });
    card
}

fn merged(rig: &Rig, id: i64) -> Value {
    until(rig, id, "the merge", |card| !card["merged_sha"].is_null())
}

/// The runs of a card, oldest first.
fn runs(rig: &Rig, id: i64) -> Vec<Value> {
    let mut runs = rig.get(&format!("/api/cards/{id}/runs")).as_array().unwrap().clone();
    runs.sort_by_key(|run| run["id"].as_i64());
    runs
}

/// The first `count` work runs of the card, once they are over.
fn worked(rig: &Rig, id: i64, count: usize) -> Vec<Value> {
    wait("the end of the runs", || {
        let runs: Vec<Value> =
            runs(rig, id).into_iter().filter(|run| run["kind"] == "work").collect();
        let over = runs.iter().take(count).all(|run| !run["ended_at"].is_null());
        (runs.len() >= count && over).then_some(runs)
    })
}

/// A run of the card that is going on.
fn running(rig: &Rig, id: i64) -> Value {
    wait("a run of the card", || {
        runs(rig, id).into_iter().find(|run| run["ended_at"].is_null() && !run["session"].is_null())
    })
}

fn why(rig: &Rig, id: i64) -> Value {
    rig.get(&format!("/api/cards/{id}/why"))["why"].clone()
}

fn sentence(rig: &Rig, id: i64) -> String {
    rig.run(&["why", &id.to_string()]).ok().trim().to_owned()
}

fn events(rig: &Rig) -> Vec<Value> {
    rig.get("/api/events?limit=1000").as_array().unwrap().clone()
}

/// The kinds of the journal, oldest first, with the card each is about.
fn kinds(rig: &Rig) -> Vec<(String, Option<i64>)> {
    let events = events(rig).into_iter();
    events.map(|e| (e["kind"].as_str().unwrap().to_owned(), e["card_id"].as_i64())).collect()
}

fn lead(rig: &Rig, args: &[&str]) -> Ran {
    rig.run_as(&rig.lead_token(), args)
}

/// What waits for the user, as the home page reads it.
fn home(rig: &Rig) -> Value {
    rig.get("/api/home")
}

/// The lead's inbox as it is, nothing acknowledged.
fn inbox(rig: &Rig) -> Value {
    lead(rig, &["--json", "inbox"]).json()
}

fn ids(list: &Value) -> Vec<i64> {
    list.as_array().unwrap().iter().map(|item| item["id"].as_i64().unwrap()).collect()
}

/// The cards the lead's notices of that kind are about.
fn noticed(inbox: &Value, kind: &str) -> Vec<i64> {
    let notices = inbox["notices"].as_array().unwrap().iter();
    notices.filter(|n| n["kind"] == kind).map(|n| n["card"].as_i64().unwrap()).collect()
}

/// The line that rides on a digest while an answer is not applied.
fn reminder(request: i64, card: i64) -> String {
    format!(
        "request {request} (card {card}) was answered and is not applied yet: `wzdr request \
         applied {request} -m \"<what was done>\"`"
    )
}

/// The sentence of a refusal of the API with that status; the command was run with `--json`.
fn refusal(ran: Ran, status: u64) -> String {
    assert_eq!((ran.code, ran.out.as_str()), (1, ""), "{}", ran.err);
    let error: Value = serde_json::from_str(&ran.err).unwrap();
    assert_eq!(error["error"]["status"], status, "{error}");
    error["error"]["message"].as_str().unwrap().to_owned()
}

/// One call of the API with that token: the status and the body. A body makes it a `POST`.
fn call(rig: &Rig, token: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build().into();
    let url = format!("{}{path}", rig.url());
    let bearer = format!("Bearer {token}");
    let sent = match body {
        Some(body) => agent.post(&url).header("Authorization", &bearer).send_json(body),
        None => agent.get(&url).header("Authorization", &bearer).call(),
    };
    let mut response = sent.unwrap();
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// The call is refused to this token, with a sentence: 403, and the sentence.
fn forbidden(rig: &Rig, token: &str, path: &str, body: Option<Value>) -> String {
    let (status, reply) = call(rig, token, path, body);
    assert_eq!((status, &reply["error"]["code"]), (403, &"forbidden".into()), "{path}: {reply}");
    reply["error"]["message"].as_str().unwrap().to_owned()
}

fn head(repo: &Path, name: &str) -> String {
    git(repo, &["rev-parse", name])
}

fn id(card: i64) -> String {
    card.to_string()
}

fn executable(path: &Path, text: &str) {
    support::write_executable(path, text);
}

fn stop(rig: &mut Rig) {
    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
}

fn pause(rig: &Rig, on: bool) {
    let word = if on { "on" } else { "off" };
    rig.run(&["setting", "set", "dispatcher.paused", word]).ok();
}

/// The folder of the card's work, which its run's sandbox writes: `<home>/projects/repo/work/<id>-<slug>`.
fn work_folder(rig: &Rig, card: i64) -> Option<PathBuf> {
    let prefix = format!("{card}-");
    let folders = std::fs::read_dir(rig.home.join("projects/repo/work")).ok()?;
    let mut folders = folders.map(|entry| entry.unwrap());
    let found = folders.find(|e| e.file_name().to_string_lossy().starts_with(&prefix))?;
    Some(found.path())
}

/// The agent's own hands: a `post-commit` hook, which the fake agent's `git commit` runs inside its
/// sandbox. It leaves the run's token in the card's work folder, then runs `more` — shell that may
/// read `$subject`, the subject of the commit, and `$work`, the folder.
fn hands(rig: &Rig, more: &str) {
    let hook = format!(
        "#!/bin/sh\nwork=$(ls -d '{home}'/projects/repo/work/\"$WZDR_CARD\"-*)\n\
         printf '%s' \"$WZDR_TOKEN\" > \"$work/token\"\n\
         subject=$(git log -1 --format=%s)\n{more}\n",
        home = rig.home.display(),
    );
    executable(&rig.repo.join(".git/hooks/post-commit"), &hook);
}

/// The token of the card's run, once its hook has left it.
fn token_of(rig: &Rig, card: i64) -> String {
    wait("the run's token", || {
        let token = std::fs::read_to_string(work_folder(rig, card)?.join("token")).ok()?;
        (token.len() == 64).then_some(token)
    })
}

/// A comment of several lines, by whoever holds the token: the body goes by standard input.
fn comment(rig: &Rig, token: &str, card: i64, body: &str) {
    let mut command = rig.command(&["card", "comment", &id(card), "-"]);
    command.env("WZDR_TOKEN", token);
    let said = rig.feed(command, body);
    assert_eq!(said.code, 0, "{}", said.err);
}

/// The gesture asked from that card, once it is there.
fn gesture_of(rig: &Rig, card: i64) -> Value {
    wait("the gesture", || {
        let mine = rig.get("/api/cards?holder=user");
        mine.as_array().unwrap().iter().find(|c| c["gesture_for"] == card).cloned()
    })
}

/// The event of that kind about that card, and the one the journal wrote right after it.
fn and_next(rig: &Rig, kind: &str, card: i64) -> (Value, Value) {
    let events = events(rig);
    let at = events.iter().rposition(|e| e["kind"] == kind && e["card_id"] == card);
    let at = at.unwrap_or_else(|| panic!("no {kind} about card {card}"));
    (events[at].clone(), events.get(at + 1).cloned().unwrap_or(Value::Null))
}

fn database(rig: &Rig) -> rusqlite::Connection {
    rusqlite::Connection::open(rig.home.join("wzdr.db")).unwrap()
}

/// Where a program of the system is: the folders the rig's own `PATH` names.
fn program(name: &str) -> PathBuf {
    let folders = ["/usr/local/bin", "/usr/bin", "/bin"];
    let found = folders.iter().map(|folder| Path::new(folder).join(name)).find(|p| p.exists());
    found.unwrap_or_else(|| panic!("no `{name}` on this machine"))
}

// S10 — a decision, end to end: an agent asks it with a form and freezes its card; the user answers;
// nobody marks it applied; then the agent does.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s10_a_decision_end_to_end() {
    let Some(rig) = board() else { return };
    let asker = card(&rig, "asks the width", &format!("ask-form {DECISION}"), BY_HAND);

    // The agent asks and stops: its run ends well, the card is frozen on the request.
    let first = worked(&rig, asker, 1).remove(0);
    assert_eq!(
        (&first["outcome"], &first["cause"]),
        (&"succeeded".into(), &"asked".into()),
        "{first}"
    );
    let open = rig.get("/api/requests?open=true");
    let request = open[0]["id"].as_i64().unwrap();
    assert_eq!(
        (&open[0]["asked_by"], &open[0]["run_id"], &open[0]["card_id"]),
        (&"worker-1".into(), &first["id"], &asker.into())
    );
    let frozen = rig.card(asker)["frozen"].clone();
    assert_eq!(
        (&frozen["until_request"], &frozen["reason"]),
        (&request.into(), &"Which width for the glyph?".into()),
        "{frozen}"
    );

    // The request is on the home page, and counted.
    let page = home(&rig);
    assert_eq!((ids(&page["awaiting"]["requests"]), &page["count"]), (vec![request], &1.into()));
    let said = rig.run(&["awaiting"]).ok();
    let line =
        format!("request {request} (card {asker}) from worker-1: Which width for the glyph?");
    assert!(said.starts_with("1 waiting for you\n") && said.contains(&line), "{said}");

    // The user answers — the body the page posts. Dispatching is paused, so that what thaws the card
    // can only be the answer itself, and so that « nobody marks it applied » lasts.
    pause(&rig, true);
    let entry = rig.card(asker)["entry_seq"].as_i64().unwrap();
    let body =
        json!({"choice": "wider", "values": {"copies": 12}, "text": "On the grey filament."});
    let (status, answered) =
        call(&rig, &rig.token(), &format!("/api/requests/{request}/answer"), Some(body));
    assert_eq!(status, 200, "{answered}");
    // The answer names the option's id, and the field's value is a number.
    let answer = &answered["answer"];
    assert_eq!(answer["choice"], "wider");
    assert!(answer["values"]["copies"].is_number(), "{answer}");
    assert_eq!(answer["values"]["copies"].as_f64(), Some(12.0));
    assert_eq!(rig.run(&["--json", "request", "list"]).json()[0]["answer"], *answer);

    // The card thawed in the answer's own transaction: nothing else ran, and the journal wrote the
    // thaw right after the answer, as the system. The entry is new: the card asks for a run again.
    let thawed = rig.card(asker);
    assert_eq!((&thawed["frozen"], thawed["entry_seq"].as_i64()), (&Value::Null, Some(entry + 1)));
    let (said, next) = and_next(&rig, "request.answered", asker);
    assert_eq!(
        (&next["kind"], &next["actor"], &next["card_id"], &next["data"]["how"]),
        (&"card.unfrozen".into(), &"system".into(), &asker.into(), &"request".into()),
        "{next}"
    );
    assert_eq!(next["id"].as_i64(), said["id"].as_i64().map(|id| id + 1));
    assert_eq!(runs(&rig, asker).len(), 1);

    // The answer is « to apply »: on the home page, and at the end of the lead's digest.
    let page = home(&rig);
    assert_eq!((ids(&page["awaiting"]["requests"]), &page["count"]), (vec![], &0.into()));
    assert_eq!(
        (ids(&page["answers"]), &page["answers"][0]["applied_at"]),
        (vec![request], &Value::Null)
    );
    let told = lead(&rig, &["inbox"]).ok();
    assert_eq!(told.lines().last(), Some(reminder(request, asker).as_str()), "{told}");
    assert_eq!(ids(&inbox(&rig)["unapplied"]), [request]);

    // Its agent is launched again — the script is the card's to change: the fake agent plays its
    // whole script at each launch — and is told the label and the value, not the id.
    let next = format!(
        "fake:\ncomment acting on the answer\napplied {request}\ncommit glyph.txt twelve \
         copies\nmove review\n"
    );
    rig.run(&["card", "edit", &id(asker), "-d", &next]).ok();
    pause(&rig, false);
    in_review(&rig, asker);
    let work = worked(&rig, asker, 2);
    assert_eq!(work.len(), 2, "{work:?}");
    assert_eq!(
        (&work[1]["resumed_from"], &work[1]["session"], &work[1]["cause"]),
        (&work[0]["id"], &work[0]["session"], &"delivered".into())
    );
    let message = rig.home.join(format!("runs/{}/context/prompt.md", work[1]["id"]));
    let message = std::fs::read_to_string(message).unwrap();
    let words = "Your request « Which width for the glyph? » was answered: Go to 12 mm — How many \
                 copies: 12 — On the grey filament.";
    assert!(message.contains(words), "{message}");

    // The agent marked it: neither on the home page nor in the digest any more.
    let marked = rig.get(&format!("/api/requests/{request}"));
    assert_eq!(marked["applied_by"], "worker-1");
    assert!(marked["applied_at"].is_i64(), "{marked}");
    let page = home(&rig);
    let to_apply: Vec<&Value> =
        page["answers"].as_array().unwrap().iter().filter(|a| a["applied_at"].is_null()).collect();
    assert_eq!((to_apply.len(), &page["answers"][0]["applied_by"]), (0, &"worker-1".into()));
    assert_eq!(ids(&inbox(&rig)["unapplied"]), [0i64; 0]);
    let told = lead(&rig, &["inbox"]).ok();
    assert!(!told.contains("is not applied yet"), "{told}");
    assert!(kinds(&rig).contains(&("request.applied".to_owned(), Some(asker))));
}

// S11 — a wrong form, a wrong answer. Nobody but the user is needed: the rules are the same for all.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s11_a_wrong_form_a_wrong_answer() {
    let rig = Rig::with_project();
    let card = plain(&rig, "frozen on its question");
    let source = |name: &str, text: &str| {
        let path = rig.root.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let ask = |file: &str| {
        rig.run(&["--json", "request", "ask", &id(card), "--source", file, "--freeze"])
    };

    // A form with five faults: one option, none recommended, no reason, an id that is none, a link
    // that is no web address. One refusal names the five.
    let wrong = r#"{"kind":"decision","text":"Which one?","form":{"options":[{"id":"Keep 11",
        "label":"Keep 11 mm"}],"why":"","links":[{"text":"the prints","url":"ftp://example.org/p"}]}}"#;
    let refused = refusal(ask(&source("wrong.json", wrong)), 400);
    assert!(refused.starts_with("the form is refused (5 problems): "), "{refused}");
    let five = [
        "options: a decision offers 2 to 5 options, this one has 1",
        "recommended: a decision recommends exactly one option, this one recommends 0",
        "why: a decision says why it recommends its option",
        "options[0].id: `Keep 11` is not an id",
        "links[0].url: `ftp://example.org/p` starts with http:// or https://",
    ];
    for problem in five {
        assert!(refused.contains(problem), "no `{problem}` in: {refused}");
    }
    assert_eq!(refused.matches("; ").count(), 4, "{refused}");
    // Nothing is stored, nothing is frozen.
    assert_eq!(rig.get("/api/requests"), json!([]));
    assert_eq!(rig.card(card)["frozen"], Value::Null);
    assert!(!kinds(&rig).iter().any(|(kind, _)| kind == "request.asked"));

    // The same question, well formed: the card is frozen on it.
    let request = ask(&source("right.json", DECISION)).json()["id"].as_i64().unwrap();
    let answer = format!("/api/requests/{request}/answer");
    let untouched = || {
        let open = rig.get(&format!("/api/requests/{request}"));
        assert_eq!((&open["answer"], &open["answered_at"]), (&Value::Null, &Value::Null), "{open}");
        assert_eq!(rig.card(card)["frozen"]["until_request"], request);
        assert!(!kinds(&rig).iter().any(|(kind, _)| kind == "request.answered"));
    };
    untouched();

    // Four wrong answers, each a 400 that says what would pass; nothing is stored.
    let wrong = [
        (
            // A reply in words to a decision.
            json!({"choice": null, "values": {}, "text": "just take the wider one"}),
            format!("request {request} needs a `choice`: give one of `keep`, `wider`, `none`"),
        ),
        (
            // « None of these », without words.
            json!({"choice": "none", "values": {}, "text": null}),
            "the choice `none` needs a `text`: say what you want instead, what you saw or what to \
             change"
                .to_owned(),
        ),
        (
            // A value for a field the form does not have.
            json!({"choice": "wider", "values": {"copies": 12, "colour": "grey"}, "text": null}),
            format!("`colour` is not a field of request {request}: answer the fields it has"),
        ),
        (
            // A number where a text is asked.
            json!({"choice": "wider", "values": {"copies": 12, "by_when": 5}, "text": null}),
            "the field `by_when` takes a text".to_owned(),
        ),
    ];
    for (body, expected) in wrong {
        let (status, reply) = call(&rig, &rig.token(), &answer, Some(body.clone()));
        assert_eq!(
            (status, reply["error"]["message"].as_str()),
            (400, Some(expected.as_str())),
            "{body}"
        );
        untouched();
    }

    // A right one closes the request; a second answer is a 409, and the first one stays.
    let right = json!({"choice": "wider", "values": {"copies": 12}, "text": null});
    let (status, closed) = call(&rig, &rig.token(), &answer, Some(right));
    assert_eq!(status, 200, "{closed}");
    let again = json!({"choice": "keep", "values": {"copies": 1}, "text": null});
    let (status, reply) = call(&rig, &rig.token(), &answer, Some(again.clone()));
    let closed_sentence = format!("request {request} is closed: ask a new one");
    assert_eq!((status, reply["error"]["message"].as_str()), (409, Some(closed_sentence.as_str())));
    assert_eq!(rig.get(&format!("/api/requests/{request}"))["answer"], closed["answer"]);

    // So does a request that was withdrawn.
    let asked = ["--json", "request", "ask", &id(card), "And this?", "--kind", "validation"];
    let withdrawn = rig.run(&asked).json()["id"].as_i64().unwrap();
    rig.run(&["request", "withdraw", &id(withdrawn)]).ok();
    let body = json!({"choice": "approved", "values": {}, "text": null});
    let (status, reply) =
        call(&rig, &rig.token(), &format!("/api/requests/{withdrawn}/answer"), Some(body));
    assert_eq!((status, &reply["error"]["code"]), (409, &"conflict".into()), "{reply}");
    assert_eq!(rig.get(&format!("/api/requests/{withdrawn}"))["answer"], Value::Null);
}

// S12 — an answer with nobody behind it: asked without a freeze, by a run that is long over.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s12_an_answer_with_nobody_behind_it() {
    let Some(mut rig) = board() else { return };
    // The fake script only asks with a freeze: the agent's hands ask this one, from its sandbox.
    hands(
        &rig,
        "[ \"$subject\" = 'asks on the way' ] && wzdr request ask \"$WZDR_CARD\" 'Which name for \
         the flag?' --kind validation > \"$work/asked.txt\" 2>&1",
    );
    let asker = card(&rig, "asks on the way", "commit a.txt asks on the way\nmove review", BY_HAND);
    in_review(&rig, asker);
    let run = worked(&rig, asker, 1).remove(0);
    assert_eq!(run["cause"], "delivered", "{run}");
    let open = rig.get("/api/requests?open=true");
    let request = open[0]["id"].as_i64().unwrap();
    assert_eq!((&open[0]["run_id"], &open[0]["asked_by"]), (&run["id"], &"worker-1".into()));
    assert_eq!(rig.card(asker)["frozen"], Value::Null);

    // The user answers. No run starts by itself: the dispatcher goes on — a card behind is worked —
    // and leaves this one to its reviewer.
    rig.run(&["request", "answer", &id(request), "--choice", "approved", "-m", "flag_v2"]).ok();
    let behind = card(&rig, "behind", "commit b.txt the next one\nmove review", BY_HAND);
    in_review(&rig, behind);
    assert_eq!(runs(&rig, asker).len(), 1);
    assert_eq!(why(&rig, asker)["code"], "reviewer_acts");

    // The lead is away, and a month passes: the test ages the answer, with SQLite.
    assert_eq!(rig.get("/api/dispatcher")["lead"]["present"], false);
    stop(&mut rig);
    // Well past the days an applied answer stays shown.
    let month = (ANSWERS_DAYS + 23) * DAY_MS;
    database(&rig)
        .execute(
            "UPDATE requests SET asked_at = asked_at - ?1, answered_at = answered_at - ?1 WHERE id = ?2",
            rusqlite::params![month, request],
        )
        .unwrap();
    rig.serve();

    // However old, the answer is still « to apply » on the home page.
    let page = home(&rig);
    let old = &page["answers"][0];
    assert_eq!((old["id"].as_i64(), &old["applied_at"]), (Some(request), &Value::Null), "{page}");
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    let now = i64::try_from(since.as_millis()).unwrap();
    assert!(old["answered_at"].as_i64().unwrap() < now - ANSWERS_DAYS * DAY_MS, "{old}");

    // The lead comes back: its first stop hands it the digest, which ends with the reminder — and
    // acknowledges it, without applying anything. The reminder is no notice, and is not silenced.
    let line = reminder(request, asker);
    let mut hook = rig.command(&["lead", "hook", "stop"]);
    hook.env("WZDR_TOKEN", rig.lead_token());
    let handed: Value = serde_json::from_str(&rig.feed(hook, "{}").ok()).unwrap();
    let told = handed["reason"].as_str().unwrap();
    assert_eq!(handed["decision"], "block");
    assert!(told.contains(&format!("the user answered request {request}")), "{told}");
    assert_eq!(told.lines().last(), Some(line.as_str()), "{told}");
    let after = inbox(&rig);
    assert_eq!(
        (after["notices"].as_array().unwrap().len(), ids(&after["unapplied"])),
        (0, vec![request])
    );
    // The next digest — a comment names the lead — ends with it again.
    rig.run(&["card", "comment", &id(asker), "@lead have a look at the flag"]).ok();
    let told = lead(&rig, &["wait", "--timeout", "30"]).ok();
    assert!(told.contains("user names you in a comment"), "{told}");
    assert_eq!(told.lines().last(), Some(line.as_str()), "{told}");
    assert_eq!(runs(&rig, asker).len(), 1);

    // `request applied` silences it, and the home page says who did.
    lead(&rig, &["request", "applied", &id(request), "-m", "renamed the flag"]).ok();
    assert_eq!(ids(&inbox(&rig)["unapplied"]), [0i64; 0]);
    rig.run(&["card", "comment", &id(asker), "@lead and now?"]).ok();
    let told = lead(&rig, &["wait", "--timeout", "30"]).ok();
    assert!(told.contains("names you") && !told.contains("is not applied yet"), "{told}");
    let old = home(&rig)["answers"][0].clone();
    assert_eq!(
        (&old["applied_by"], &old["applied_note"]),
        (&"lead".into(), &"renamed the flag".into())
    );
}

// S13 — a gesture, three ways: asked with a freeze; asked without one by a card that goes on to be
// merged; closed by the lead; and on a machine with no sandbox.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s13_a_gesture_three_ways() {
    let Some(rig) = board() else { return };
    // The fake script only asks with a freeze: the agent's hands ask the one without.
    hands(
        &rig,
        "[ \"$subject\" = 'needs a push later' ] && wzdr gesture \"$WZDR_CARD\" 'Push the tag' -d \
         'git push origin v1' > \"$work/asked.txt\" 2>&1",
    );

    // Asked with a freeze, by an agent from its own card.
    let asker = card(
        &rig,
        "needs a cable",
        "gesture Plug the cable\nnext\ncommit cable.txt plugged\nmove review",
        BY_HAND,
    );
    let gesture = gesture_of(&rig, asker);
    let plug = gesture["id"].as_i64().unwrap();
    assert_eq!(
        (&gesture["status"], &gesture["assignee"], &gesture["reviewer"], &gesture["parent_id"]),
        (&"todo".into(), &"user".into(), &Value::Null, &Value::Null),
        "{gesture}"
    );
    assert_eq!(gesture["created_by"], "worker-1");
    // The run that posted it left a frozen gesture and nothing else: it ends `asked`.
    let first = worked(&rig, asker, 1).remove(0);
    assert_eq!((&first["outcome"], &first["cause"]), (&"succeeded".into(), &"asked".into()));
    let frozen = rig.card(asker)["frozen"].clone();
    assert_eq!(
        (&frozen["until_cards"], &frozen["reason"], &frozen["by"]),
        (&json!([plug]), &"Plug the cable".into(), &"worker-1".into()),
        "{frozen}"
    );
    assert_eq!(why(&rig, asker)["code"], "frozen");
    // It waits for the user: on the home page, counted, and on their own board.
    let page = home(&rig);
    assert_eq!((ids(&page["awaiting"]["gestures"]), &page["count"]), (vec![plug], &1.into()));
    let mine = rig.run(&["board", "--mine"]).ok();
    assert!(
        mine.contains(&format!("Plug the cable (medium) · for user · gesture for #{asker}")),
        "{mine}"
    );

    // The lead tries to close it: refused, a gesture was never approved in review.
    let refused = refusal(lead(&rig, &["--json", "card", "move", &id(plug), "done"]), 409);
    assert_eq!(refused, format!("card {plug} is not approved in `review`: have it reviewed"));
    assert_eq!(rig.card(plug)["status"], "todo");
    assert_eq!(rig.card(asker)["frozen"]["until_cards"], json!([plug]));

    // The user does it. Dispatching is paused: the asker thaws in that very move, no merge has run
    // and none is needed.
    pause(&rig, true);
    rig.run(&["card", "move", &id(plug), "done"]).ok();
    assert_eq!(rig.card(asker)["frozen"], Value::Null);
    let done = rig.card(plug);
    assert_eq!((&done["status"], &done["merged_sha"]), (&"done".into(), &Value::Null));
    assert!(runs(&rig, plug).is_empty());
    let (validated, next) = and_next(&rig, "card.validated", plug);
    assert_eq!(validated["actor"], "user");
    assert_eq!(
        (&next["kind"], &next["actor"], &next["card_id"]),
        (&"card.unfrozen".into(), &"system".into(), &asker.into()),
        "{next}"
    );
    // The gesture done is news: the asking card asks for a run again, and the agent goes on.
    assert_eq!(rig.card(asker)["entry_seq"], 2);
    assert_eq!(home(&rig)["awaiting"]["gestures"], json!([]));
    pause(&rig, false);
    let second = worked(&rig, asker, 2).remove(1);
    assert_eq!(second["resumed_from"], first["id"], "{second}");
    assert_eq!(second["cause"], "delivered", "{second}");
    assert_eq!(home(&rig)["awaiting"]["gestures"], json!([]));
    assert_eq!(rig.card(asker)["status"], "review");
    assert_eq!(git(&rig.repo, &["show", &format!("card/{asker}:cable.txt")]), "plugged");

    // Asked without a freeze, by a card that goes on: it is validated and merged while the gesture
    // is open. A gesture is not a sub-card.
    let goes_on = card(&rig, "goes on", "commit tag.txt needs a push later\nmove review", BY_HAND);
    in_review(&rig, goes_on);
    let push = gesture_of(&rig, goes_on);
    assert_eq!((&push["title"], &push["parent_id"]), (&"Push the tag".into(), &Value::Null));
    assert!(push["created_by"].as_str().unwrap().starts_with("worker-"), "{push}");
    assert_eq!(rig.card(goes_on)["frozen"], Value::Null);
    rig.run(&["card", "review", &id(goes_on), "approve", "-m", "fine"]).ok();
    rig.run(&["card", "move", &id(goes_on), "done"]).ok();
    let landed = merged(&rig, goes_on);
    assert_eq!(landed["merged_sha"], head(&rig.repo, "main").as_str());
    assert!(rig.repo.join("tag.txt").exists());
    let push = rig.card(push["id"].as_i64().unwrap());
    assert_eq!((&push["status"], &push["archived_at"]), (&"todo".into(), &Value::Null), "{push}");

    // On a machine with no sandbox: the server's `PATH` holds git and a shell, and no sandbox program.
    let bare = Rig::bare();
    let bin = bare.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for name in ["git", "sh"] {
        std::os::unix::fs::symlink(program(name), bin.join(name)).unwrap();
    }
    let mut serve = bare.command(&["serve", "--port", "0", "--detach"]);
    serve.env("PATH", &bin);
    let served: Ran = serve.output().unwrap().into();
    served.ok();
    bare.run(&["init"]).ok();
    fake_roles(&bare);
    assert_eq!(bare.get("/api/dispatcher")["sandbox"]["ok"], false);
    // No agent runs here, and no merge.
    let waits = card(&bare, "waits for a hand", "commit a.txt never\nmove review", BY_HAND);
    assert_eq!(why(&bare, waits)["code"], "sandbox_unavailable");
    let install = [
        "--json",
        "gesture",
        &id(waits),
        "Install the sandbox",
        "-d",
        "As the page says.",
        "--freeze",
    ];
    let install = bare.run(&install).json()["id"].as_i64().unwrap();
    assert_eq!(bare.card(waits)["frozen"]["until_cards"], json!([install]));
    // The user's move thaws the asker all the same: a gesture has nothing to merge.
    bare.run(&["card", "move", &id(install), "done"]).ok();
    assert_eq!(bare.card(waits)["frozen"], Value::Null);
    let done = bare.card(install);
    assert_eq!((&done["status"], &done["merged_sha"]), (&"done".into(), &Value::Null));
    assert_eq!(why(&bare, install)["code"], "sandbox_unavailable");
    assert!(runs(&bare, install).is_empty() && runs(&bare, waits).is_empty());
}

// S14 — the asking run ends three ways: it asked a request with a freeze and a gesture with a
// freeze, then succeeded, failed, or was stopped by the user. Each on a fresh card.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s14_the_asking_run_ends_three_ways() {
    let Some(rig) = board() else { return };
    let asks = "ask-form {\"kind\":\"validation\",\"text\":\"Is the palette fine?\"}\ngesture Log \
                the harness in";
    let ends = [
        ("it stops there", asks.to_owned(), ("succeeded", "asked")),
        ("its harness fails", format!("{asks}\nexit 3"), ("failed", "harness_error")),
        ("the user stops it", format!("{asks}\nsleep 60000"), ("stopped", "by_human")),
    ];
    for (title, script, (outcome, cause)) in ends {
        let asker = card(&rig, title, &script, BY_HAND);
        let gesture = gesture_of(&rig, asker)["id"].as_i64().unwrap();
        if cause == "by_human" {
            let run = running(&rig, asker)["id"].to_string();
            rig.run(&["run", "stop", &run]).ok();
        }
        let run = worked(&rig, asker, 1).remove(0);
        assert_eq!((&run["outcome"], &run["cause"]), (&outcome.into(), &cause.into()), "{title}");

        // The request is open, the gesture is in « to do », nothing was withdrawn.
        let asked = rig.get(&format!("/api/cards/{asker}/requests"));
        let asked = asked.as_array().unwrap();
        assert_eq!(asked.len(), 1, "{title}: {asked:?}");
        let request = &asked[0];
        assert_eq!(request["run_id"], run["id"], "{title}");
        assert_eq!(
            (&request["answered_at"], &request["withdrawn_at"]),
            (&Value::Null, &Value::Null),
            "{title}"
        );
        let kept = rig.card(gesture);
        assert_eq!(
            (&kept["status"], &kept["archived_at"]),
            (&"todo".into(), &Value::Null),
            "{title}"
        );
        let about: Vec<String> = kinds(&rig)
            .into_iter()
            .filter(|(_, card)| *card == Some(asker))
            .map(|(k, _)| k)
            .collect();
        for undone in ["request.withdrawn", "card.unfrozen", "card.archived"] {
            assert!(!about.iter().any(|kind| kind == undone), "{title}: {about:?}");
        }
        // The card is frozen on both: the freeze asked last joined the request's.
        let frozen = rig.card(asker)["frozen"].clone();
        assert_eq!(frozen["until_cards"], json!([gesture]), "{title}: {frozen}");
        assert_eq!(frozen["until_request"], request["id"], "{title}: {frozen}");
        assert_eq!(why(&rig, asker)["code"], "frozen", "{title}");
        let page = home(&rig)["awaiting"].clone();
        assert!(ids(&page["requests"]).contains(&request["id"].as_i64().unwrap()), "{title}");
        assert!(ids(&page["gestures"]).contains(&gesture), "{title}");
    }
    // The three cards are still held once every run is over: one run each, and no other started.
    let all = rig.get("/api/runs");
    assert_eq!(all.as_array().unwrap().len(), 3, "{all}");
}

// S15 — a comment that must wake nobody: five that name nobody, then one real `@lead`, one real `@user`.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s15_a_comment_that_must_wake_nobody() {
    let Some(rig) = board() else { return };
    hands(&rig, "");
    // An agent at work, whose token the test writes with: what an agent pastes has several lines.
    let card = card(&rig, "talks a lot", "commit a.txt at work\nsleep 60000", BY_HAND);
    let agent = token_of(&rig, card);
    let run = running(&rig, card)["id"].to_string();

    // The lead watches: whatever wakes it ends this command.
    lead(&rig, &["inbox", "--ack"]).ok();
    let mut watch = rig.command(&["wait", "--timeout", "120"]);
    watch.env("WZDR_TOKEN", rig.lead_token());
    let mut watch = watch.spawn().unwrap();
    wait("the watch", || (rig.get("/api/dispatcher")["lead"]["armed"] == true).then_some(()));

    // Four comments of the agent: a pasted log, e-mail addresses, longer names, a quoted line.
    let nobody = [
        "The build log:\n```\nerror: cannot reach @lead or @user at step 3\n```\nThat is all.",
        "Mail the report to me@lead.example and to boss@user.example.",
        "Ask @leader, @lead-2 or @username, and `@lead` in the code.",
        "> @lead please validate, and @user please look\n\nThe line above is last week's.",
    ];
    for body in nobody {
        comment(&rig, &agent, card, body);
    }
    // The lead's own comment naming itself; and the user's, naming the user.
    lead(&rig, &["card", "comment", &id(card), "Note to self: @lead validates this tomorrow."])
        .ok();
    rig.run(&["card", "comment", &id(card), "@user remember the cable"]).ok();

    // They wake nobody and write no row: the journal's events name nobody (the key is not there).
    let commented = |rig: &Rig| -> Vec<Value> {
        let events = events(rig).into_iter();
        events
            .filter(|e| e["kind"] == "card.commented")
            .map(|e| e["data"]["mentions"].clone())
            .collect()
    };
    assert_eq!(commented(&rig), vec![Value::Null; 6]);
    let page = home(&rig);
    assert_eq!((&page["awaiting"]["mentions"], &page["count"]), (&json!([]), &0.into()));
    assert_eq!(noticed(&inbox(&rig), "mentioned"), [0i64; 0]);
    assert_eq!(rig.get("/api/dispatcher")["lead"]["pending"], 0);
    assert!(watch.try_wait().unwrap().is_none(), "the watch was woken");

    // One real `@lead`: one notice in the lead's digest, which wakes its watch.
    comment(&rig, &agent, card, "The cable is missing.\n@lead, can you look?");
    let told: Ran = watch.wait_with_output().unwrap().into();
    let told = told.ok();
    let line = format!("- card {card}: worker-1 names you in a comment");
    assert_eq!(told.lines().filter(|l| *l == line).count(), 1, "{told}");
    assert_eq!(told.matches("names you").count(), 1, "{told}");
    assert_eq!(home(&rig)["awaiting"]["mentions"], json!([]));

    // One real `@user`: one row, on the home page until it is read.
    let body = "For the record, @user: the export is in `out/`.";
    comment(&rig, &agent, card, body);
    assert_eq!(commented(&rig)[6..], [json!(["lead"]), json!(["user"])]);
    let page = home(&rig);
    let rows = page["awaiting"]["mentions"].as_array().unwrap();
    assert_eq!((rows.len(), &page["count"]), (1, &1.into()), "{page}");
    assert_eq!(
        (&rows[0]["author"], &rows[0]["card_id"], &rows[0]["excerpt"]),
        (&"worker-1".into(), &card.into(), &body.into())
    );
    let said = rig.run(&["awaiting"]).ok();
    assert!(said.contains(&format!("mention on card {card} by worker-1: {body}")), "{said}");
    // It is the user's, not the lead's.
    assert_eq!(noticed(&inbox(&rig), "mentioned"), [0i64; 0]);

    // Read: gone.
    let (status, read) =
        call(&rig, &rig.token(), "/api/mentions/read", Some(json!({"card": card})));
    assert_eq!((status, &read["count"]), (200, &1.into()), "{read}");
    let page = home(&rig);
    assert_eq!((&page["awaiting"]["mentions"], &page["count"]), (&json!([]), &0.into()));
    rig.run(&["run", "stop", &run]).ok();
}

// S16 — an agent reaches for what is the user's, with its run's token.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s16_an_agent_reaches_for_what_is_the_users() {
    let Some(rig) = board() else { return };
    hands(&rig, "");
    // What is the user's: a note, a mention to read, an answer given on somebody else's card.
    rig.run(&["note", "add", "ZEBRA-7 opens the safe"]).ok();
    let theirs = plain(&rig, "somebody else's");
    lead(&rig, &["card", "comment", &id(theirs), "@user this one is ready"]).ok();
    let asked = ["--json", "request", "ask", &id(theirs), "Ship it?", "--kind", "validation"];
    let answered = lead(&rig, &asked).json()["id"].as_i64().unwrap();
    rig.run(&["request", "answer", &id(answered), "--choice", "approved"]).ok();

    // An agent at work on its own card, and its own request.
    let mine = card(&rig, "reaches out", "commit a.txt at work\nsleep 60000", BY_HAND);
    let agent = token_of(&rig, mine);
    let run = running(&rig, mine)["id"].to_string();
    let asked = ["--json", "request", "ask", &id(mine), "May I?", "--kind", "validation"];
    let own = rig.run_as(&agent, &asked).json()["id"].as_i64().unwrap();
    let before = events(&rig).len();

    // Seven reaches, seven refusals.
    let yes = json!({"choice": "approved", "values": {}, "text": null});
    let gesture =
        json!({"title": "Give me the key", "description": "Paste the token.", "freeze": false});
    let reaches = [
        ("/api/home", None, "only the user or the lead may read this"),
        ("/api/notes", None, "only the user or the lead may use the notepad"),
        ("/api/logbook", None, "only the user or the lead may read this"),
        ("/api/mentions/read", Some(json!({})), "only the user reads the mentions"),
        (&*format!("/api/requests/{own}/answer"), Some(yes), "only the user answers a request"),
        (
            &*format!("/api/requests/{answered}/applied"),
            Some(json!({"note": "mine now"})),
            "only the user, the lead or an agent of the request's card marks an answer applied",
        ),
        (
            &*format!("/api/cards/{theirs}/gestures"),
            Some(gesture),
            &*format!(
                "an agent may ask a gesture on its own card only: ask the user or the lead for \
                 card {theirs}"
            ),
        ),
    ];
    for (path, body, expected) in reaches {
        assert_eq!(forbidden(&rig, &agent, path, body), expected, "{path}");
    }
    // Nor does it write a note, make a card of one or discard it; nor read a run's log — its own —
    // or the lead's inbox.
    forbidden(&rig, &agent, "/api/notes", Some(json!({"text": "mine"})));
    forbidden(&rig, &agent, "/api/notes/1/card", Some(json!({"project": "repo"})));
    forbidden(&rig, &agent, "/api/notes/1/discard", Some(json!({})));
    forbidden(&rig, &agent, &format!("/api/runs/{run}/log"), None);
    forbidden(&rig, &agent, "/api/lead/inbox", None);

    // Nothing changed: no event, the request open, the answer to apply, the mention unread.
    assert_eq!(events(&rig).len(), before);
    assert_eq!(rig.get(&format!("/api/requests/{own}"))["answered_at"], Value::Null);
    assert_eq!(rig.get(&format!("/api/requests/{answered}"))["applied_at"], Value::Null);
    let page = home(&rig);
    assert_eq!(page["awaiting"]["mentions"].as_array().unwrap().len(), 1, "{page}");
    let cards = rig.get("/api/cards");
    assert!(cards.as_array().unwrap().iter().all(|c| c["gesture_for"].is_null()), "{cards}");

    // The journal it may read holds no note's text: the note's id, and no more.
    let (status, journal) = call(&rig, &agent, "/api/events?limit=1000", None);
    assert_eq!(status, 200);
    let text = journal.to_string();
    assert!(!text.contains("ZEBRA") && !text.contains("opens the safe"), "{text}");
    let noted = journal.as_array().unwrap().iter().find(|e| e["kind"] == "note.added").unwrap();
    assert_eq!(noted["data"], json!({"id": 1}), "{noted}");
    // And the token was a good one all along: its own lane is open.
    let (status, _) = call(
        &rig,
        &agent,
        &format!("/api/cards/{mine}/comments"),
        Some(json!({"body": "still at work"})),
    );
    assert_eq!(status, 201);
    rig.run(&["run", "stop", &run]).ok();
}

// S17 — dusk, while the user reads. The clock, the forty steps, the flip and the first paint are the
// page's (`app/e2e/human.spec.ts`, `app/src/theme/cycle.test.ts`); what the binary holds of the
// scenario is played here: the mode and the place are settings of the user's, kept by the server,
// and the page it serves carries both palettes and the rule that takes the fade away.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s17_dusk_while_the_user_reads() {
    let mut rig = Rig::with_project();
    let setting = |rig: &Rig, key: &str| rig.run(&["setting", "get", key]).ok().trim().to_owned();
    // Nothing is set: the mode is `auto`, and no place on Earth is a default.
    assert_eq!(
        (setting(&rig, "ui.theme"), setting(&rig, "ui.location")),
        (String::new(), String::new())
    );

    // The user forces dark, and gives the place the sun's hours are computed for.
    rig.run(&["setting", "set", "ui.theme", "dark"]).ok();
    rig.run(&["setting", "set", "ui.location", "48.85,2.35"]).ok();
    let changed: Vec<Value> =
        events(&rig).into_iter().filter(|e| e["kind"] == "setting.changed").collect();
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert_eq!(changed[0]["data"], json!({"key": "ui.theme", "from": null, "to": "dark"}));
    // What is no mode and no place is refused, with what would pass.
    let refused = refusal(rig.run(&["--json", "setting", "set", "ui.theme", "dusk"]), 400);
    assert!(refused.contains("give `auto`, `light`, `dark` or nothing"), "{refused}");
    let refused = refusal(rig.run(&["--json", "setting", "set", "ui.location", "91,0"]), 400);
    assert!(refused.contains("`<latitude>,<longitude>` in degrees"), "{refused}");
    // The mode is the user's: the lead does not change it.
    let refused = refusal(lead(&rig, &["--json", "setting", "set", "ui.theme", "light"]), 403);
    assert_eq!(refused, "only the user changes the board's configuration");

    // A reload, and a restart: the forced mode holds, and the page reads it at its first request.
    stop(&mut rig);
    rig.serve();
    assert_eq!(
        (setting(&rig, "ui.theme").as_str(), setting(&rig, "ui.location").as_str()),
        ("dark", "48.85,2.35")
    );
    let settings = rig.get("/api/settings");
    assert_eq!(
        (&settings["ui_theme"], &settings["ui_location"]),
        (&"dark".into(), &"48.85,2.35".into()),
        "{settings}"
    );

    // The page this binary serves: its style sheet holds the dark palette for a forced mode, the
    // system's side before the theme's script has run, and no fade under reduced motion.
    let page = rig.body("/");
    let sheet =
        page.split('"').find(|part| part.ends_with(".css")).unwrap_or_else(|| panic!("{page}"));
    let sheet = rig.body(sheet);
    for rule in [
        ":root[data-theme=dark]",
        "prefers-color-scheme:dark",
        ":root:not([data-theme])",
        "prefers-reduced-motion:reduce",
        "::view-transition-old(root)",
    ] {
        assert!(
            sheet.replace(['\'', '"', ' '], "").contains(rule),
            "no `{rule}` in the style sheet"
        );
    }
    // Back to the clock.
    rig.run(&["setting", "set", "ui.theme", "auto"]).ok();
    assert_eq!(setting(&rig, "ui.theme"), "auto");
}

// S18 — an upgrade from I1: a database of version 2 holding an answered decision, an open trial and
// a card frozen on it meets this binary.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s18_an_upgrade_from_i1() {
    let mut rig = Rig::with_project();
    let decided = plain(&rig, "decided long ago");
    let waiting = plain(&rig, "waits for a trial");
    stop(&mut rig);
    // The database as version 2 left it — what migrations 3, 4, 5, 6 and 7 added is taken out — holding what
    // I1 wrote: labels and positions, no form.
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    let hour_ago = i64::try_from(since.as_millis()).unwrap() - 3_600_000;
    let conn = database(&rig);
    conn.execute_batch(
        "DROP TRIGGER projects_one_owner; DROP TRIGGER project_repos_one_owner;
         ALTER TABLE cards DROP COLUMN repo_id; DROP TABLE project_repos;
         DELETE FROM schema_migrations WHERE version = 7;
         DROP TABLE project_specs; DELETE FROM schema_migrations WHERE version = 6;
         DROP TABLE project_links; ALTER TABLE projects DROP COLUMN description;
         ALTER TABLE projects DROP COLUMN status; ALTER TABLE projects DROP COLUMN spec_version;
         DELETE FROM schema_migrations WHERE version = 5;
         DROP TABLE mentions; DROP TABLE notes; DROP INDEX events_by_at; DROP INDEX runs_by_start;
         DELETE FROM schema_migrations WHERE version = 4;
         ALTER TABLE requests DROP COLUMN form; ALTER TABLE requests DROP COLUMN applied_by;
         ALTER TABLE requests DROP COLUMN applied_at; ALTER TABLE requests DROP COLUMN applied_note;
         ALTER TABLE requests ADD COLUMN options TEXT NOT NULL DEFAULT '[]';
         ALTER TABLE cards DROP COLUMN gesture_for;
         DELETE FROM schema_migrations WHERE version = 3;",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO requests (id, card_id, kind, text, options, asked_by, asked_at, answer,
                               answered_by, answered_at)
         VALUES (1, ?1, 'decision', 'Which width?', '[\"Keep \\\"11\\\" mm\",\"Go to 12 mm\"]',
                 'worker-1', ?3, '{\"options\":[1],\"text\":\"but slowly\"}', 'user', ?3),
                (2, ?2, 'trial', 'Does the lid close?', '[]', 'worker-1', ?3, NULL, NULL, NULL)",
        rusqlite::params![decided, waiting, hour_ago],
    )
    .unwrap();
    conn.execute(
        "UPDATE cards SET frozen_at = ?2, frozen_by = 'worker-1', frozen_reason = 'Does the lid close?',
                          frozen_until_request = 2 WHERE id = ?1",
        rusqlite::params![waiting, hour_ago],
    )
    .unwrap();
    drop(conn);
    let backup_folder = rig.home.join("backups");
    let backups = || -> Vec<String> {
        let Ok(folder) = std::fs::read_dir(&backup_folder) else { return Vec::new() };
        let names = folder.map(|file| file.unwrap().file_name().to_string_lossy().into_owned());
        names.filter(|name| name.starts_with("wzdr-before-")).collect()
    };
    assert_eq!(backups(), [""; 0]);

    // The binary of I2 meets it: a backup of the board as it was, then migrations 3 and 4.
    rig.serve();
    let kept = backups();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].starts_with("wzdr-before-0003-"), "{kept:?}");
    let before = rusqlite::Connection::open(backup_folder.join(&kept[0])).unwrap();
    let old: (i64, String) = before
        .query_row(
            "SELECT (SELECT max(version) FROM schema_migrations), options FROM requests WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(old, (2, "[\"Keep \\\"11\\\" mm\",\"Go to 12 mm\"]".to_owned()));
    assert_eq!(rig.get("/api/health")["schema"], 7);

    // The decision's labels are options with ids, and its answer names one.
    let decision = rig.get("/api/requests/1");
    let options: Vec<(&str, &str)> = decision["form"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["id"].as_str().unwrap(), o["label"].as_str().unwrap()))
        .collect();
    assert_eq!(options, [("o1", "Keep \"11\" mm"), ("o2", "Go to 12 mm")]);
    assert_eq!(decision["answer"], json!({"choice": "o2", "values": {}, "text": "but slowly"}));
    // The old answer is not « to apply »: nothing is owed for what was answered before.
    assert_eq!(decision["applied_by"], "system");
    assert_eq!(ids(&inbox(&rig)["unapplied"]), [0i64; 0]);
    let page = home(&rig);
    assert!(
        page["answers"].as_array().unwrap().iter().all(|a| !a["applied_at"].is_null()),
        "{page}"
    );

    // The trial is still open, and its card still frozen on it; it waits for the user.
    let trial = rig.get("/api/requests/2");
    assert_eq!((&trial["answered_at"], &trial["applied_by"]), (&Value::Null, &Value::Null));
    assert_eq!(rig.card(waiting)["frozen"]["until_request"], 2);
    assert_eq!(why(&rig, waiting)["code"], "frozen");
    assert_eq!((ids(&page["awaiting"]["requests"]), &page["count"]), (vec![2], &1.into()));

    // Both are drawn: `request show` prints a request as its page reads it.
    let shown = rig.run(&["request", "show", "1"]).ok();
    for part in ["Which width?", "Keep \"11\" mm", "Go to 12 mm", "but slowly", "Applied by system"]
    {
        assert!(shown.contains(part), "no `{part}` in:\n{shown}");
    }
    let shown = rig.run(&["request", "show", "2"]).ok();
    assert!(shown.contains("Does the lid close?") && shown.contains("trial"), "{shown}");

    // And the freeze of I1 is met by an answer of I2: the card thaws.
    rig.run(&["request", "answer", "2", "--choice", "passed"]).ok();
    assert_eq!(rig.card(waiting)["frozen"], Value::Null);
    assert_eq!(ids(&inbox(&rig)["unapplied"]), [2]);
}

// S19 — a card only the user can validate, while the lead validates the others.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s19_a_card_only_the_user_can_validate() {
    let Some(rig) = board() else { return };
    assert_eq!(rig.run(&["setting", "get", "delegation"]).ok().trim(), "on");
    let script = "commit {}.txt the work\nmove review\nreview approve read and run";

    // Three approved cards: one by a review role; one by the lead itself; one the lead worked on,
    // approved by a review role.
    let by_role = card(&rig, "approved by a role", &script.replace("{}", "a"), WORK);
    let by_lead = card(
        &rig,
        "approved by the lead",
        &script.replace("{}", "b"),
        &["--reviewer", "lead", "--status", "todo"],
    );
    let description = "fake:\nreview approve read and run\n";
    let created = [
        "--json",
        "card",
        "create",
        "worked on by the lead",
        "-d",
        description,
        "--assignee",
        "lead",
        "--reviewer",
        "qc",
        "--status",
        "todo",
    ];
    let of_lead = rig.run(&created).json()["id"].as_i64().unwrap();
    lead(&rig, &["card", "take", &id(of_lead)]).ok();
    lead(&rig, &["card", "move", &id(of_lead), "review"]).ok();
    approved(&rig, by_role);
    in_review(&rig, by_lead);
    worked(&rig, by_lead, 1);
    lead(&rig, &["card", "review", &id(by_lead), "approve", "-m", "read"]).ok();
    approved(&rig, of_lead);
    approved(&rig, by_lead);

    // What the home page lists: `(card, the lead may validate it)`, and the count.
    let listed = |rig: &Rig| -> (Vec<(i64, bool)>, u64) {
        let page = home(rig);
        let validations = page["awaiting"]["validations"].as_array().unwrap().iter();
        let mut list: Vec<(i64, bool)> = validations
            .map(|v| (v["card"]["id"].as_i64().unwrap(), v["lead_validates"].as_bool().unwrap()))
            .collect();
        list.sort_unstable();
        (list, page["count"].as_u64().unwrap())
    };
    let users = "and waits to be validated by the user.";
    let either = "and waits to be validated by the user or the lead.";

    // The first is the lead's: listed apart, not counted. The two others are the user's: counted.
    assert_eq!(listed(&rig), (vec![(by_role, true), (by_lead, false), (of_lead, false)], 2));
    let said = rig.run(&["awaiting"]).ok();
    assert!(said.starts_with("2 waiting for you\n"), "{said}");
    assert!(
        said.contains(&format!(
            "to validate: card {by_lead} approved by the lead (approved by lead)"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "to validate: card {of_lead} worked on by the lead (approved by qc-"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!("the lead may validate: card {by_role} approved by a role")),
        "{said}"
    );
    // `wzdr why` says « the user », and not « or the lead », of the two.
    assert!(sentence(&rig, by_role).ends_with(either));
    for card in [by_lead, of_lead] {
        assert!(sentence(&rig, card).ends_with(users), "{}", sentence(&rig, card));
        assert_eq!(why(&rig, card)["delegation"], false);
    }
    // The lead is told of the first, and of neither of the others.
    assert_eq!(noticed(&inbox(&rig), "awaiting_validation"), [by_role]);
    // Its move to `done` by the command line is the 403 that names the user.
    for card in [by_lead, of_lead] {
        let refused = refusal(lead(&rig, &["--json", "card", "move", &id(card), "done"]), 403);
        assert_eq!(
            refused,
            format!("the lead worked on or approved card {card}: the user validates it")
        );
        assert_eq!(rig.card(card)["status"], "review");
    }

    // The user turns `delegation` off: the three are counted, and the lead validates none.
    rig.run(&["setting", "set", "delegation", "off"]).ok();
    assert_eq!(listed(&rig), (vec![(by_role, false), (by_lead, false), (of_lead, false)], 3));
    assert!(sentence(&rig, by_role).ends_with(users));
    let refused = refusal(lead(&rig, &["--json", "card", "move", &id(by_role), "done"]), 403);
    assert_eq!(refused, "delegation is off: the user validates");
    // On again: one leaves the count.
    rig.run(&["setting", "set", "delegation", "on"]).ok();
    assert_eq!(listed(&rig), (vec![(by_role, true), (by_lead, false), (of_lead, false)], 2));

    // The lead validates the one that is its own; the two others stay the user's.
    lead(&rig, &["card", "move", &id(by_role), "done"]).ok();
    let done = merged(&rig, by_role);
    assert_eq!((&done["validated_by"], &done["delegated"]), (&"lead".into(), &true.into()));
    assert_eq!(listed(&rig), (vec![(by_lead, false), (of_lead, false)], 2));

    // A fourth card, approved by a review role of its author's own harness: the lead's, under `prefer`.
    let same = card(&rig, "same harness", &script.replace("{}", "d"), WORK);
    let read = approved(&rig, same);
    assert_eq!(read["reviewed_harness"], "fake");
    assert_eq!(listed(&rig), (vec![(by_lead, false), (of_lead, false), (same, true)], 2));
    assert!(noticed(&inbox(&rig), "awaiting_validation").contains(&same));
    // The user asks for another harness: the card becomes the user's at the setting's change.
    rig.run(&["setting", "set", "review.cross_harness", "require"]).ok();
    assert_eq!(listed(&rig), (vec![(by_lead, false), (of_lead, false), (same, false)], 3));
    assert!(sentence(&rig, same).ends_with(users));
    let refused = refusal(lead(&rig, &["--json", "card", "move", &id(same), "done"]), 403);
    assert!(
        refused.starts_with(&format!(
            "the approval of card {same} is not independent: the user validates it"
        )),
        "{refused}"
    );
    // The user validates what only the user can.
    for card in [by_lead, of_lead, same] {
        rig.run(&["card", "move", &id(card), "done"]).ok();
        assert_eq!(rig.card(card)["delegated"], false);
    }
    assert_eq!(listed(&rig), (vec![], 0));
}
