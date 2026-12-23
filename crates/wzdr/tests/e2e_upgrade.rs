//! The upgrade, played from the homes the binaries of the earlier versions wrote (plan of I4, §12.2).
//!
//! `scripts/upgrade-fixture.sh` wrote `fixtures/homes/<version>/` with the binary of that version;
//! `Rig::from_home` makes each again and today's binary starts on it. Nothing here makes an old
//! database by taking migrations out of a new one, and a migration adds no line here: the schema's
//! number is `SCHEMA_VERSION`, and what a home holds is read in the homes' page.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use support::{HOMES, Ran, Rig, git, held, sandbox, wait};
use wzdr_store::SCHEMA_VERSION;

/// The cards the script of the homes makes, by what they are (`fixtures/homes/README.md`).
const MERGED: i64 = 1;
const IN_REVIEW: i64 = 2;
const IN_BACKLOG: i64 = 3;
const FROZEN: i64 = 4;
const OF_THE_SECOND: i64 = 5;
const AT_WORK: i64 = 6;
const GESTURE: i64 = 7;
const ON_THE_REPOSITORY_MORE: i64 = 8;
/// The run that worked on `AT_WORK` when the old server was stopped.
const STOPPED_RUN: i64 = 7;

/// Every home of the folder, oldest first: a version more is a folder more.
fn versions() -> Vec<String> {
    let folders = std::fs::read_dir(HOMES).unwrap().map(|entry| entry.unwrap());
    let mut versions: Vec<String> = folders
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    versions.sort();
    assert!(versions.len() >= 3, "{versions:?}");
    versions
}

/// The schema's number of a home: the migrations its binary held.
fn schema_of(version: &str) -> u32 {
    u32::try_from(held(version, "schema_migrations")).unwrap()
}

/// The backups written before a migration; the daily one is not counted.
fn backups(rig: &Rig) -> Vec<String> {
    let Ok(folder) = std::fs::read_dir(rig.home.join("backups")) else { return Vec::new() };
    let names = folder.map(|file| file.unwrap().file_name().to_string_lossy().into_owned());
    let mut names: Vec<_> = names.filter(|name| name.starts_with("wzdr-before-")).collect();
    names.sort();
    names
}

fn count(conn: &rusqlite::Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
}

fn applied(database: &Path) -> Vec<u32> {
    let conn = rusqlite::Connection::open(database).unwrap();
    let mut rows = conn.prepare("SELECT version FROM schema_migrations ORDER BY version").unwrap();
    rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

/// One backup before the first migration the home lacks, holding the board as its binary left it;
/// none for a home that lacks no migration. The schema is this binary's.
fn assert_migrated(rig: &Rig, version: &str) {
    let kept = backups(rig);
    let old = schema_of(version);
    if old < SCHEMA_VERSION {
        assert_eq!(kept.len(), 1, "{kept:?}");
        let start = format!("wzdr-before-{:04}-", old + 1);
        assert!(kept[0].starts_with(&start) && kept[0].ends_with(".db"), "{kept:?}");
        let before = rusqlite::Connection::open(rig.home.join("backups").join(&kept[0])).unwrap();
        for table in ["schema_migrations", "cards", "runs", "events"] {
            assert_eq!(count(&before, table), held(version, table), "{version}: {table}");
        }
    } else {
        assert_eq!(kept, [""; 0], "{version} lacks no migration");
    }
    assert_eq!(rig.get("/api/health")["schema"], SCHEMA_VERSION);
    let all: Vec<u32> = (1..=SCHEMA_VERSION).collect();
    assert_eq!(applied(&rig.home.join("wzdr.db")), all);
}

/// The runs of a card, oldest first.
fn runs(rig: &Rig, id: i64) -> Vec<Value> {
    let mut runs = rig.get(&format!("/api/cards/{id}/runs")).as_array().unwrap().clone();
    runs.sort_by_key(|run| run["id"].as_i64());
    runs
}

/// `(kind, outcome, cause)` of each.
fn ends(runs: &[Value]) -> Vec<(&str, &str, &str)> {
    fn word(value: &Value) -> &str {
        value.as_str().unwrap_or("")
    }
    runs.iter()
        .map(|run| (word(&run["kind"]), word(&run["outcome"]), word(&run["cause"])))
        .collect()
}

fn comments(rig: &Rig, id: i64) -> Vec<(String, String)> {
    let comments = rig.get(&format!("/api/cards/{id}/comments"));
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    comments.as_array().unwrap().iter().map(|c| (text(&c["author"]), text(&c["body"]))).collect()
}

fn lead(rig: &Rig, args: &[&str]) -> Ran {
    rig.run_as(&rig.lead_token(), args)
}

fn stop(rig: &mut Rig) {
    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
}

/// The home of `version` with today's binary started on it; `None` where no sandbox runs: the card
/// that was at work is launched again at the start.
fn upgraded(version: &str) -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let mut rig = Rig::from_home(version);
    rig.serve();
    Some(rig)
}

/// The merged card, the one in review with its verdict and the one in backlog are where they were,
/// with their comments and their runs; the second project's card has its deliverable.
fn assert_the_board_is_whole(rig: &Rig, version: &str) {
    let board = rig.get("/api/cards");
    let cards = board.as_array().unwrap();
    assert_eq!(cards.len() as i64, held(version, "cards"), "{version}");

    let merged = rig.card(MERGED);
    assert_eq!(
        [&merged["title"], &merged["status"], &merged["validated_by"], &merged["review_state"]],
        ["merged before the upgrade", "done", "user", "approved"]
    );
    // The commit it was merged at is on the main branch of the repository made again.
    let sha = merged["merged_sha"].as_str().unwrap();
    assert_eq!(git(&rig.repo, &["rev-parse", "main"]), sha);
    assert_eq!(merged["approved_sha"], sha, "a fast-forward");
    let delivered = ("work", "succeeded", "delivered");
    let reviewed = ("review", "succeeded", "delivered");
    assert_eq!(ends(&runs(rig, MERGED)), [delivered, reviewed, ("merge", "succeeded", "merged")]);
    assert_eq!(comments(rig, MERGED), [("qc-1".to_owned(), "read and run".to_owned())]);

    let read = rig.card(IN_REVIEW);
    assert_eq!(
        [&read["title"], &read["status"], &read["review_state"], &read["reviewed_by"]],
        ["in review with its verdict", "review", "approved", "qc-1"]
    );
    assert_eq!(read["approved_sha"], git(&rig.repo, &["rev-parse", "card/2"]));
    assert_eq!(ends(&runs(rig, IN_REVIEW)), [delivered, reviewed]);
    assert_eq!(
        comments(rig, IN_REVIEW),
        [
            ("qc-1".to_owned(), "nothing to say".to_owned()),
            ("lead".to_owned(), "@user two.txt is ready for you".to_owned())
        ]
    );

    let kept = rig.card(IN_BACKLOG);
    assert_eq!([&kept["title"], &kept["status"]], ["kept in backlog", "backlog"]);
    assert_eq!(kept["assignee"], Value::Null);
    assert_eq!(runs(rig, IN_BACKLOG), [Value::Null; 0]);

    // The second project's card, and the deliverable handed over from its folder; none in the first.
    let theirs = rig.card(OF_THE_SECOND);
    assert_eq!([&theirs["title"], &theirs["status"]], ["kept in the second", "backlog"]);
    assert_eq!(theirs["project_id"], 2);
    let delivered = rig.get("/api/deliverables?project=second");
    let delivered = delivered.as_array().unwrap();
    assert_eq!(delivered.len() as i64, held(version, "deliverables"));
    let guide = &delivered[0];
    assert_eq!(
        [
            &guide["domain"],
            &guide["element"],
            &guide["file"],
            &guide["what"],
            &guide["delivered_by"]
        ],
        ["docs", "guide", "guide.md", "the guide", "user"],
        "{guide}"
    );
    assert_eq!(guide["card_id"], OF_THE_SECOND);
    assert_eq!(rig.get("/api/deliverables?project=repo"), json!([]));
}

/// The two requests: the decision of two labels, answered with one and a line of text; the trial an
/// agent asked, still open, its card frozen on it. A request of the first version had labels and
/// places: they are read as options with ids and an answer that names one.
fn assert_the_requests(rig: &Rig) {
    let decision = rig.get("/api/requests/1");
    assert_eq!(
        [&decision["kind"], &decision["text"], &decision["asked_by"], &decision["answered_by"]],
        ["decision", "Which width?", "lead", "user"]
    );
    assert_eq!(decision["card_id"], IN_BACKLOG);
    let options: Vec<(&str, &str)> = decision["form"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["id"].as_str().unwrap(), o["label"].as_str().unwrap()))
        .collect();
    assert_eq!(options, [("o1", "Keep \"11\" mm"), ("o2", "Go to 12 mm")]);
    assert_eq!(decision["answer"], json!({"choice": "o2", "values": {}, "text": "but slowly"}));

    let trial = rig.get("/api/requests/2");
    assert_eq!(
        [&trial["kind"], &trial["text"], &trial["asked_by"]],
        ["trial", "Does the lid close?", "worker-1"]
    );
    assert_eq!((&trial["answered_at"], &trial["withdrawn_at"]), (&Value::Null, &Value::Null));
    let frozen = rig.card(FROZEN);
    assert_eq!([&frozen["title"], &frozen["status"]], ["waits for a trial", "in_progress"]);
    assert_eq!(frozen["frozen"]["until_request"], 2);
    assert_eq!(frozen["frozen"]["by"], "worker-1");
    assert_eq!(ends(&runs(rig, FROZEN)), [("work", "succeeded", "asked")]);
    assert_eq!(rig.get(&format!("/api/cards/{FROZEN}/why"))["why"]["code"], "frozen");
}

/// The card a run worked on when the old server was stopped is launched again: its new run resumes
/// the stopped one, in the same session, and its worktree is made again.
fn assert_the_run_resumes(rig: &Rig) {
    let resumed = wait("the run of the card that was at work", || {
        let runs = runs(rig, AT_WORK);
        runs.into_iter().find(|run| run["ended_at"].is_null() && !run["session"].is_null())
    });
    let all = runs(rig, AT_WORK);
    assert_eq!(ends(&all[..1]), [("work", "stopped", "server_shutdown")]);
    assert_eq!(all[0]["id"], STOPPED_RUN);
    assert_eq!(resumed["resumed_from"], STOPPED_RUN);
    assert_eq!(resumed["session"], all[0]["session"]);
    assert_eq!(resumed["session"], format!("fake-{STOPPED_RUN}"));
    let card = rig.card(AT_WORK);
    assert_eq!([&card["title"], &card["status"]], ["at work across the upgrade", "in_progress"]);
    // The export held the card's branch and no worktree: the engine made it again, on the commit the
    // stopped run left. (A resumed run knows its session before its worktree is ready, a file being
    // checked out is first empty, and the script played again commits once more: the file's first
    // line is waited for, and the commit is an ancestor.)
    let worktree = rig.repo.join(format!(".worktrees/card-{AT_WORK}"));
    wait("the worktree of the card that was at work", || {
        let work = std::fs::read_to_string(worktree.join("work.txt")).ok()?;
        work.starts_with("half of the work\n").then_some(())
    });
    let left = all[0]["head_sha"].as_str().unwrap();
    git(&rig.repo, &["merge-base", "--is-ancestor", left, &format!("card/{AT_WORK}")]);
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What became of each skill this binary installs, read from the home's own folder against the
/// repository's: `kept` (edited by the user: left alone), `replaced` (as that version wrote it, and
/// changed since), `written` (that version had none), `same`.
fn assert_the_skills(rig: &Rig, version: &str) -> BTreeMap<&'static str, Vec<String>> {
    let before = Path::new(HOMES).join(version).join("skills");
    let after = rig.home.join("skills");
    let released = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let manifest = |folder: &Path| -> Value {
        serde_json::from_str(&text(&folder.join("manifest.json"))).unwrap()
    };
    let (known, offered) = (manifest(&before), manifest(&after));
    let mut became: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for (name, sum) in offered["files"].as_object().unwrap() {
        let (new, installed) = (text(&released.join(name)), text(&after.join(name)));
        let beside = after.join(name).with_extension("md.new");
        let what = match std::fs::read_to_string(before.join(name)) {
            Err(_) => "written",
            Ok(old) if old == new => "same",
            Ok(old) if installed == old => "kept",
            Ok(_) => "replaced",
        };
        match what {
            // The new text is beside it — unless this binary offers what that version already had.
            "kept" => assert_eq!(beside.exists(), known["files"][name] != *sum, "{name}"),
            _ => {
                assert!(installed == new, "{name} was {what}: it is not the text of this version");
                assert!(!beside.exists(), "{name} was {what}: nothing beside it");
            }
        }
        if beside.exists() {
            assert!(text(&beside) == new, "{name}: the text beside it is not this version's");
        }
        became.entry(what).or_default().push(name.clone());
    }
    // The skill the script edited is the user's: never overwritten.
    let edited = text(&after.join("board/SKILL.md"));
    assert!(edited == text(&before.join("board/SKILL.md")), "the edited skill was overwritten");
    assert!(edited.ends_with("My own note.\n"));
    assert_eq!(became["kept"], ["board/SKILL.md"], "{became:?}");
    became
}

/// A card created after the upgrade is worked, reviewed and merged.
fn assert_a_new_card_goes_through(rig: &Rig) {
    let before = git(&rig.repo, &["rev-parse", "main"]);
    let script =
        "fake:\ncommit after.txt made after the upgrade\nmove review\nreview approve read\n";
    let created = [
        "--json",
        "card",
        "create",
        "made after the upgrade",
        "-d",
        script,
        "--project",
        "repo",
        "--assignee",
        "worker",
        "--reviewer",
        "qc",
        "--status",
        "todo",
    ];
    let id = rig.run(&created).json()["id"].as_i64().unwrap();
    wait("the approval of the new card", || {
        let card = rig.card(id);
        let over = runs(rig, id).iter().all(|run| !run["ended_at"].is_null());
        (card["review_state"] == "approved" && over).then_some(())
    });
    rig.run(&["card", "move", &id.to_string(), "done"]).ok();
    let merged = wait("the merge of the new card", || {
        Some(rig.card(id)).filter(|card| !card["merged_sha"].is_null())
    });
    let main = git(&rig.repo, &["rev-parse", "main"]);
    assert_eq!(merged["merged_sha"], main);
    assert_ne!(main, before);
    assert_eq!(text(&rig.repo.join("after.txt")), "made after the upgrade\n");
    let kinds: Vec<_> =
        ends(&runs(rig, id)).into_iter().map(|(kind, ..)| kind.to_owned()).collect();
    assert_eq!(kinds, ["work", "review", "merge"]);
}

/// What the home page counts for the user.
fn owed(rig: &Rig) -> i64 {
    rig.get("/api/home")["count"].as_i64().unwrap()
}

// 1 — from the first version: a board of schema 2.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn t01_from_the_first_version() {
    let version = "v0.1.0";
    let Some(rig) = upgraded(version) else { return };
    assert_eq!(schema_of(version), 2);
    assert_migrated(&rig, version);
    let kept = backups(&rig);
    assert!(kept[0].starts_with("wzdr-before-0003-"), "{kept:?}");

    assert_the_board_is_whole(&rig, version);
    // The two requests of that version, read as today's: S18 holds their every clause.
    assert_the_requests(&rig);
    assert_eq!(rig.get("/api/requests/1")["applied_by"], "system");
    assert_eq!(owed(&rig), held(version, "owed"));
    assert_the_run_resumes(&rig);

    // The skills: the edited one kept with the new text beside it, one that version installed and
    // this one changed replaced, one this version adds written — and the lead told.
    let became = assert_the_skills(&rig, version);
    for what in ["kept", "replaced", "written"] {
        assert!(became.contains_key(what), "no skill was {what}: {became:?}");
    }
    assert!(became["written"].contains(&"asking/SKILL.md".to_owned()), "{became:?}");
    assert!(rig.home.join("skills/board/SKILL.md.new").exists());
    let inbox = lead(&rig, &["--json", "inbox"]).json();
    let notices = inbox["notices"].as_array().unwrap();
    let told = notices.iter().find(|notice| notice["kind"] == "skill_kept");
    let told = told.unwrap_or_else(|| panic!("{inbox}"))["text"].as_str().unwrap();
    assert!(told.contains("board/SKILL.md"), "{told}");

    assert_a_new_card_goes_through(&rig);
}

// 2 — from the second version: a board of schema 4, with what that version added.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn t02_from_the_second_version() {
    let version = "v0.2.0";
    let Some(rig) = upgraded(version) else { return };
    assert_eq!(schema_of(version), 4);
    assert_migrated(&rig, version);
    let kept = backups(&rig);
    assert!(kept[0].starts_with("wzdr-before-0005-"), "{kept:?}");

    assert_the_board_is_whole(&rig, version);
    assert_the_requests(&rig);
    assert_the_run_resumes(&rig);
    assert_the_skills(&rig, version);
    assert_what_the_second_version_added(&rig, version);
    assert_a_new_card_goes_through(&rig);
}

/// The gesture, the note and the request with its form; the home page's count is what that board
/// owes.
fn assert_what_the_second_version_added(rig: &Rig, version: &str) {
    let gesture = rig.card(GESTURE);
    assert_eq!(
        [&gesture["title"], &gesture["status"], &gesture["assignee"], &gesture["created_by"]],
        ["Plug the printer in", "todo", "user", "lead"]
    );
    assert_eq!(gesture["gesture_for"], IN_BACKLOG);
    assert_eq!(gesture["description"], "It is on the shelf; nothing can go wrong.");

    let notes = rig.get("/api/notes");
    let notes = notes.as_array().unwrap();
    assert_eq!(notes.len() as i64, held(version, "notes"));
    assert_eq!(notes[0]["text"], "Ask for a wider lid");

    // The trial was asked with a form: its steps, what to look at, what to fill.
    let form = rig.get("/api/requests/2")["form"].clone();
    assert_eq!(form["context"], "The lid is printed two tenths wider.");
    assert_eq!(form["steps"], json!(["Print the lid.", "Put it on the box."]));
    assert_eq!(form["criteria"], json!(["It closes without force."]));
    assert_eq!(form["fields"][0]["id"], "seconds");
    assert_eq!(form["fields"][0]["kind"], json!({"type": "number", "unit": "s"}));
    // The decision named its recommended option, and its answer waits to be applied.
    let decision = rig.get("/api/requests/1");
    assert_eq!(decision["form"]["options"][1]["recommended"], true);
    assert_eq!(decision["applied_by"], Value::Null);

    // What waits for the user: the open trial, the gesture, the comment that names them.
    let page = rig.get("/api/home");
    let ids = |list: &Value| -> Vec<i64> {
        list.as_array().unwrap().iter().map(|item| item["id"].as_i64().unwrap()).collect()
    };
    assert_eq!(ids(&page["awaiting"]["requests"]), [2]);
    assert_eq!(page["count"], held(version, "owed"), "{page}");
}

// 3 — from the third version: the schema this plan was written on.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn t03_from_the_third_version() {
    let version = "v0.3.0";
    let Some(rig) = upgraded(version) else { return };
    assert_eq!(schema_of(version), 7);
    // No backup before a migration while this binary has none more; one as soon as it has.
    assert_migrated(&rig, version);
    assert_eq!(backups(&rig).is_empty(), SCHEMA_VERSION == schema_of(version));

    assert_the_board_is_whole(&rig, version);
    assert_the_requests(&rig);
    assert_the_run_resumes(&rig);
    assert_the_skills(&rig, version);
    assert_what_the_second_version_added(&rig, version);

    // Both projects, the link, the specification's two versions, the repository more and its card.
    let projects = rig.get("/api/projects");
    let told: Vec<_> = projects
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                ["slug", "status", "repo"].map(|key| p[key].as_str().unwrap().to_owned()),
                p["spec_version"].as_i64().unwrap(),
                p["builds_on"].clone(),
            )
        })
        .collect();
    let path = |folder: &str| rig.root.join(folder).to_str().unwrap().to_owned();
    assert_eq!(projects.as_array().unwrap().len() as i64, held(version, "projects"));
    assert_eq!(
        told,
        [
            (["repo".to_owned(), "active".to_owned(), path("repo")], 2, json!([])),
            (["second".to_owned(), "active".to_owned(), path("repo2")], 0, json!(["repo"])),
        ]
    );
    assert_eq!(rig.get("/api/projects/repo")["used_by"], json!(["second"]));
    let versions = rig.get("/api/projects/repo/spec/versions");
    let numbers: Vec<_> =
        versions.as_array().unwrap().iter().map(|v| v["version"].clone()).collect();
    assert_eq!(numbers.len() as i64, held(version, "project_specs"));
    let spec = rig.run(&["project", "spec", "repo"]);
    assert_eq!(spec.out, "What the app is.\nAnd what it is not.\n", "{}", spec.err);
    let repos = rig.get("/api/projects/second/repos");
    let repos = repos.as_array().unwrap();
    assert_eq!(repos.len() as i64, held(version, "project_repos"));
    assert_eq!([&repos[0]["name"], &repos[0]["path"]], ["service", path("repo3").as_str()]);
    let card = rig.card(ON_THE_REPOSITORY_MORE);
    assert_eq!([&card["title"], &card["repo"]], ["on the repository more", "service"]);
    assert_eq!(card["project_id"], 2);

    // The board draws two blocks.
    let drawn = rig.run(&["board"]).ok();
    let lanes: Vec<&str> = drawn.lines().filter(|line| line.starts_with("== ")).collect();
    assert_eq!(lanes.len(), 2, "{drawn}");
    assert!(lanes[0].starts_with("== repo [active] repo ("), "{drawn}");
    assert!(lanes[1].starts_with("== second [active] second ("), "{drawn}");

    assert_a_new_card_goes_through(&rig);
}

// 4 — a second start on each home writes no other backup, and no event but the start's own two.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn t04_a_second_start_changes_nothing() {
    if !sandbox() {
        return;
    }
    for version in versions() {
        let mut rig = Rig::from_home(&version);
        rig.serve();
        let kept = backups(&rig);
        // The card that was at work is launched again at every start: the dispatcher is paused, so
        // that the second start is alone in the journal.
        wait("the run of the card that was at work", || {
            runs(&rig, AT_WORK).into_iter().find(|run| run["ended_at"].is_null())
        });
        rig.run(&["setting", "set", "dispatcher.paused", "on"]).ok();
        stop(&mut rig);
        let last = |rig: &Rig| -> i64 {
            let conn = rusqlite::Connection::open(rig.home.join("wzdr.db")).unwrap();
            conn.query_row("SELECT max(id) FROM events", [], |row| row.get(0)).unwrap()
        };
        let before = last(&rig);
        let skills = folder_text(&rig.home.join("skills"));

        rig.serve();
        assert_eq!(backups(&rig), kept, "{version}");
        let events = rig.get(&format!("/api/events?after={before}"));
        let kinds: Vec<&str> =
            events.as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["server.started", "server.recovered"], "{version}");
        assert_eq!(folder_text(&rig.home.join("skills")), skills, "{version}");
        stop(&mut rig);
        assert_eq!(last(&rig), before + 2, "{version}");
    }
}

/// Every file under `folder`, by its path from it.
fn folder_text(folder: &Path) -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    let mut left = vec![folder.to_owned()];
    while let Some(next) = left.pop() {
        for entry in std::fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                left.push(path);
            } else {
                found.insert(path.strip_prefix(folder).unwrap().to_owned(), text(&path));
            }
        }
    }
    found
}

// 5 — each home's `config.toml` is migrated once, with the file as it was beside it, and every
// project goes on merging locally.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn t05_the_configuration_is_migrated_once_and_kept_beside() {
    let beside = |rig: &Rig| -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&rig.home)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("config.toml") && name != "config.toml")
            .collect();
        names.sort();
        names
    };
    for version in versions() {
        let written = text(&Path::new(HOMES).join(&version).join("config.toml"));
        let mut rig = Rig::from_home(&version);
        rig.serve();
        assert_eq!(rig.get("/api/health")["schema"], SCHEMA_VERSION);
        for project in rig.get("/api/projects").as_array().unwrap() {
            assert_eq!(project["merge_mode"], "local", "{version}: {project}");
        }
        stop(&mut rig);
        let migrated = text(&rig.home.join("config.toml"));
        assert!(migrated.starts_with("config_version = 2\n"), "{version}: {migrated}");
        assert_eq!(beside(&rig), ["config.toml.v1.bak"], "{version}");
        assert_eq!(text(&rig.home.join("config.toml.v1.bak")), written, "{version}");

        rig.serve();
        stop(&mut rig);
        assert_eq!(text(&rig.home.join("config.toml")), migrated, "{version}");
        assert_eq!(beside(&rig), ["config.toml.v1.bak"], "{version}");
        assert_eq!(text(&rig.home.join("config.toml.v1.bak")), written, "{version}");
    }
}

// 6 — no fixture holds a row of `tokens`, a path of a machine, or a line the public check refuses;
// and each holds what the homes' page says. Read from the files, not from a started home.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn t06_the_homes_hold_nothing_of_a_machine() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let homes = Path::new(HOMES).strip_prefix(&repository).unwrap().to_str().unwrap().to_owned();
    for version in versions() {
        let folder = Path::new(HOMES).join(&version);
        let dump = text(&folder.join("db.sql"));
        assert!(dump.contains("CREATE TABLE tokens"), "{version}");
        assert!(!dump.contains("INSERT INTO \"tokens\""), "{version} holds a row of tokens");
        // The page's counts are the dump's: a row is one statement, at the start of a line.
        let page = text(&Path::new(HOMES).join("README.md"));
        let head = page.lines().find(|line| line.starts_with("| Home ")).unwrap();
        let tables = head.split('|').map(|cell| cell.trim().trim_matches('`'));
        let tables: Vec<&str> =
            tables.filter(|name| dump.contains(&format!("CREATE TABLE {name} "))).collect();
        assert!(tables.len() >= 8, "{version}: {tables:?}");
        for table in tables {
            let rows = dump.lines().filter(|l| l.starts_with(&format!("INSERT INTO \"{table}\" ")));
            assert_eq!(rows.count() as i64, held(&version, table), "{version}: {table}");
        }

        // A path that starts with `/`: where a value starts — after a quote, a space or `=` — in
        // every file of the home. The two exceptions are not paths of a machine: the sandbox's own
        // folders, as a skill names them to an agent, and a route of the API.
        let mut paths = Vec::new();
        for (file, text) in folder_text(&folder) {
            for (number, line) in text.lines().enumerate() {
                let mut rest = line;
                while let Some(at) = rest.find('/') {
                    let before = rest[..at].chars().next_back();
                    let after = &rest[at + 1..];
                    let starts = before.is_none_or(|c| "'\"`=( \t:,".contains(c));
                    let named = after.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
                    let allowed =
                        ["api/", "home/agent", "tmp"].iter().any(|ok| after.starts_with(ok));
                    if starts && named && !allowed {
                        let shown: String = line.chars().take(160).collect();
                        paths.push(format!("{}:{}: {shown}", file.display(), number + 1));
                    }
                    rest = after;
                }
            }
        }
        paths.truncate(20);
        assert_eq!(paths, [""; 0], "{version}: a path of a machine");
        // And no placeholder but the three.
        for (file, text) in folder_text(&folder) {
            for found in text.match_indices("{{").map(|(at, _)| &text[at..]) {
                let known = support::HOME_REPOS.iter().any(|name| found.starts_with(name));
                assert!(known && file == Path::new("db.sql"), "{version}, {}", file.display());
            }
        }
    }

    // The public check itself, on the tracked files: none of its hits is a file of the homes.
    let check = Command::new(repository.join("scripts/public-check.sh")).output().unwrap();
    let hits = String::from_utf8(check.stdout).unwrap();
    let ours: Vec<&str> = hits.lines().filter(|line| line.starts_with(&homes)).collect();
    assert_eq!(ours, [""; 0]);
    let tracked = git(&repository, &["ls-files", "--", &homes]);
    for version in versions() {
        let dump = format!("{homes}/{version}/db.sql");
        assert!(tracked.lines().any(|line| line == dump), "{dump} is not tracked: not checked");
    }
}
