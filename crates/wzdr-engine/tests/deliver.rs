//! Deliveries on disk (tests 3 to 9 and 13 of C16).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use support::Rig;
use time::OffsetDateTime;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId, RunKind, Status};
use wzdr_core::ports::{DeliverRequest, Deliverable};
use wzdr_core::snapshot::Launch;
use wzdr_engine::{Ctx, deliver};
use wzdr_harness::{HarnessSet, HostEnv};
use wzdr_sandbox::detect;

/// A board with its deliveries and no dispatcher: nothing is launched behind the test's back.
struct Bench {
    rig: Rig,
    ctx: Ctx,
    card: CardId,
}

impl Bench {
    fn new() -> Bench {
        let rig = Rig::with(wzdr_core::model::SandboxMode::Off);
        let host = HostEnv {
            home: rig.home.clone(),
            self_exe: std::env::current_exe().unwrap(),
            path: Vec::new(),
            program_override: None,
            auth_mode: None,
        };
        let ctx = Ctx::new(
            rig.store.clone(),
            HarnessSet::standard(false),
            rig.home.clone(),
            Rig::config(),
            detect(),
            host,
        );
        let card = rig.card_in(Status::Review, "user");
        Bench { rig, ctx, card }
    }

    /// A file of the card's work folder, holding `text`.
    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.rig.work(self.card).join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn request(&self, source: &Path) -> DeliverRequest {
        DeliverRequest {
            card: self.card,
            run: None,
            source: source.display().to_string(),
            domain: "docs".into(),
            element: "guide".into(),
            what: Some("the user's\nguide".into()),
            by: Actor::Human,
        }
    }

    fn deliver(&self, name: &str, text: &str) -> Result<Deliverable, Error> {
        deliver::deliver(&self.ctx, &self.request(&self.file(name, text)))
    }

    fn element(&self) -> PathBuf {
        self.rig.home.join("projects/demo/deliverables/docs/guide")
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.element().join(path)).unwrap()
    }

    /// The files of the element, the current rows and the read-me's list.
    fn sets(&self) -> [Vec<String>; 3] {
        let files: Vec<String> = names(&self.element())
            .into_iter()
            .filter(|name| name != "README.md" && name != "versions")
            .collect();
        let rows = self.rig.store.deliverables("demo", true).unwrap();
        let rows = rows.into_iter().map(|row| row.file).collect();
        let listed = self.read("README.md");
        let listed = listed
            .lines()
            .filter_map(|line| line.strip_prefix("- `")?.split('`').next().map(str::to_owned))
            .collect();
        [files, rows, listed]
    }
}

/// The entries of a folder, sorted; none for a folder that is not there.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = match fs::read_dir(folder) {
        Ok(entries) => {
            entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()
        }
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

fn today() -> String {
    let day = OffsetDateTime::now_utc();
    format!("{:04}-{:02}-{:02}", day.year(), u8::from(day.month()), day.day())
}

/// The day a test's deliveries were made: the one of the first folder of `versions/`.
fn day(bench: &Bench, before: &str) -> String {
    let day = names(&bench.element().join("versions")).remove(0);
    assert!(day == before || day == today(), "{day}");
    day
}

#[test]
fn t3_a_file_of_the_work_folder_is_delivered_with_its_read_me() {
    let bench = Bench::new();
    let source = bench.file("drafts/guide.md", "first");
    fs::set_permissions(&source, fs::Permissions::from_mode(0o755)).unwrap();

    let delivered = deliver::deliver(&bench.ctx, &bench.request(&source)).unwrap();

    assert_eq!((delivered.file.as_str(), delivered.card_id), ("guide.md", bench.card));
    assert_eq!(delivered.delivered_by, "user");
    assert_eq!(bench.read("guide.md"), "first");
    assert_eq!(fs::read_to_string(&source).unwrap(), "first", "a copy: the kitchen keeps its own");
    let mode = fs::metadata(bench.element().join("guide.md")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(names(&bench.element()), ["README.md", "guide.md"]);
    let readme = bench.read("README.md");
    let line = format!("from card #{} · validated: no", bench.card);
    for part in ["# docs/guide", "- `guide.md` — the user's guide · delivered on ", &line] {
        assert!(readme.contains(part), "`{part}` is not in:\n{readme}");
    }

    // The card's worktree is the other place a file comes from.
    let worktree = bench.rig.worktree(bench.card);
    fs::create_dir_all(&worktree).unwrap();
    fs::write(worktree.join("built.txt"), "built").unwrap();
    deliver::deliver(&bench.ctx, &bench.request(&worktree.join("built.txt"))).unwrap();
    assert_eq!(bench.read("built.txt"), "built");
}

#[test]
fn t4_a_second_delivery_of_a_name_keeps_the_first_in_versions() {
    let (bench, before) = (Bench::new(), today());
    bench.deliver("guide.md", "first").unwrap();
    let readme = bench.read("README.md");

    let mut request = bench.request(&bench.file("guide.md", "second"));
    request.what = Some("the new one".into());
    deliver::deliver(&bench.ctx, &request).unwrap();

    let day = day(&bench, &before);
    assert_eq!(bench.read(&format!("versions/{day}/guide.md")), "first");
    assert_eq!(bench.read("guide.md"), "second");
    assert_eq!(names(&bench.element()), ["README.md", "guide.md", "versions"]);
    assert_eq!(bench.rig.store.deliverables("demo", true).unwrap().len(), 1);
    assert_ne!(bench.read("README.md"), readme);
    assert!(bench.read("README.md").contains("the new one"));
}

#[test]
fn t5_a_third_delivery_of_the_day_goes_to_the_second_folder() {
    let (bench, before) = (Bench::new(), today());
    for text in ["first", "second", "third"] {
        bench.deliver("guide.md", text).unwrap();
    }

    let day = day(&bench, &before);
    assert_eq!(names(&bench.element().join("versions")), [day.clone(), format!("{day}-2")]);
    assert_eq!(bench.read(&format!("versions/{day}/guide.md")), "first");
    assert_eq!(bench.read(&format!("versions/{day}-2/guide.md")), "second");
    assert_eq!(bench.read("guide.md"), "third");
}

#[test]
fn t6_a_source_outside_the_card_s_folders_is_refused() {
    let bench = Bench::new();
    let work = bench.rig.work(bench.card);
    bench.file("sub/inside.txt", "inside");
    let secret = bench.rig.home.join("secret.txt");
    fs::write(&secret, "secret").unwrap();
    symlink(&secret, work.join("link.txt")).unwrap();
    symlink(&bench.rig.home, work.join("folder")).unwrap();
    assert!(Command::new("mkfifo").arg(work.join("pipe")).status().unwrap().success());
    // Another card's kitchen is outside too.
    let other = bench.rig.home.join("projects/demo/work/999-t/other.txt");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, "other").unwrap();

    // A relative path that, from here, leads to a file of the card: no folder is the server's own.
    let here = std::env::current_dir().unwrap();
    let up = "../".repeat(here.components().count() - 1);
    let relative = PathBuf::from(up).join(work.join("sub/inside.txt").strip_prefix("/").unwrap());
    assert!(relative.is_file(), "{}", relative.display());
    let refused = [
        secret,
        work.join("../../../../secret.txt"),
        work.join("link.txt"),
        work.join("folder/secret.txt"),
        bench.rig.repo.join("README.md"),
        other,
        work.join("pipe"),
        work.join("sub"),
        work.join("absent.txt"),
        relative,
    ];
    for source in refused {
        let answer = deliver::deliver(&bench.ctx, &bench.request(&source));
        assert!(matches!(answer, Err(Error::Invalid(_))), "{}: {answer:?}", source.display());
    }
    assert!(!bench.rig.home.join("projects/demo/deliverables").exists(), "nothing written");
    assert!(bench.rig.store.deliverables("demo", false).unwrap().is_empty());
}

#[test]
fn t7_a_name_that_leaves_the_folder_is_refused() {
    let bench = Bench::new();
    let source = bench.file("guide.md", "text");
    let names = [("..", "x"), ("docs", ".."), ("a", "b/c"), ("Docs", "guide"), ("docs", "Guide")];
    for (domain, element) in names.into_iter().chain([("", "guide"), ("docs", "")]) {
        let mut request = bench.request(&source);
        (request.domain, request.element) = (domain.into(), element.into());
        let answer = deliver::deliver(&bench.ctx, &request);
        assert!(matches!(answer, Err(Error::Invalid(_))), "{domain}/{element}: {answer:?}");
    }
    assert!(!bench.rig.home.join("projects/demo/deliverables").exists(), "nothing written");
}

#[test]
fn the_folder_s_own_names_cannot_be_delivered() {
    let bench = Bench::new();
    for name in ["README.md", "readme.MD", "versions", ".hidden", "two\nlines"] {
        let answer = bench.deliver(name, "text");
        assert!(matches!(answer, Err(Error::Invalid(_))), "{name:?}: {answer:?}");
    }
    assert!(!bench.rig.home.join("projects/demo/deliverables").exists(), "nothing written");

    bench.deliver("Guide.md", "text").unwrap();
    let answer = bench.deliver("guide.md", "text");
    assert!(matches!(answer, Err(Error::Invalid(_))), "{answer:?}");
}

#[test]
fn a_delivery_that_cannot_be_recorded_leaves_the_element_as_it_was() {
    let bench = Bench::new();
    // A run that does not exist: the record is refused, the files being already in place.
    let unrecorded = |name: &str, text: &str| {
        let mut request = bench.request(&bench.file(name, text));
        request.run = Some(999);
        let answer = deliver::deliver(&bench.ctx, &request);
        assert!(matches!(answer, Err(Error::Internal(_))), "{answer:?}");
    };

    unrecorded("guide.md", "never");
    assert!(!bench.element().exists());
    assert!(!bench.element().parent().unwrap().exists());

    bench.deliver("guide.md", "first").unwrap();
    let readme = bench.read("README.md");
    unrecorded("guide.md", "second");
    unrecorded("new.md", "new");
    assert_eq!(names(&bench.element()), ["README.md", "guide.md"]);
    assert_eq!(bench.read("guide.md"), "first");
    assert_eq!(bench.read("README.md"), readme);
}

#[test]
fn t8_the_read_me_follows_the_card_s_validation() {
    let bench = Bench::new();
    bench.deliver("guide.md", "text").unwrap();
    let events = bench.rig.store.subscribe();
    let move_to = |status| {
        bench.rig.store.move_card(&Actor::Human, bench.card, status, None, None, 9).unwrap();
        for event in events.try_iter() {
            deliver::on_event(&bench.ctx, &event);
        }
    };

    move_to(Status::Done);
    let readme = bench.read("README.md");
    assert!(readme.contains("validated: yes (user, 1970-01-01)"), "{readme}");

    move_to(Status::Todo);
    let readme = bench.read("README.md");
    assert!(readme.contains("validated: no"), "{readme}");
}

#[test]
fn t9_an_agent_delivers_for_its_own_card_alone() {
    let bench = Bench::new();
    // A real run of another card, and one of this card.
    let claim = |card: CardId, instance| {
        let launch = Launch {
            card,
            kind: RunKind::Work,
            role: Some("worker".into()),
            instance: Some(instance),
            harness: Some("script".into()),
            entry_seq: bench.rig.load(card).entry_seq,
            resumed_from: None,
            session: None,
            sandboxed: false,
            trial: false,
        };
        bench.rig.store.claim_run(&launch, 5).unwrap().run
    };
    let other = bench.rig.card_in(Status::Todo, "user");
    let mine = bench.rig.card_in(Status::Todo, "user");
    let (stranger, own) = (claim(other, 2), claim(mine, 1));
    let bench = Bench { card: mine, ..bench };
    let source = bench.file("guide.md", "text");
    let by = |actor: Actor, run| DeliverRequest { by: actor, run, ..bench.request(&source) };

    let request = by(bench.rig.agent(&stranger), Some(stranger.id));
    let answer = deliver::deliver(&bench.ctx, &request);
    assert!(matches!(answer, Err(Error::Forbidden(_))), "{answer:?}");
    assert!(!bench.rig.home.join("projects/demo/deliverables").exists(), "nothing written");

    let request = by(bench.rig.agent(&own), Some(own.id));
    let delivered = deliver::deliver(&bench.ctx, &request).unwrap();
    assert_eq!((delivered.delivered_by.as_str(), delivered.run_id), ("worker-1", Some(own.id)));
    for actor in [Actor::Human, Actor::Lead] {
        deliver::deliver(&bench.ctx, &by(actor.clone(), None)).unwrap();
        // Any card, not only the one an agent works on.
        let file = bench.rig.work(other).join("theirs.md");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "text").unwrap();
        let request =
            DeliverRequest { card: other, source: file.display().to_string(), ..by(actor, None) };
        assert_eq!(deliver::deliver(&bench.ctx, &request).unwrap().card_id, other);
    }
}

#[test]
fn t13_an_element_keeps_its_other_files_current() {
    let (bench, before) = (Bench::new(), today());
    bench.deliver("a.txt", "a1").unwrap();
    bench.deliver("b.txt", "b1").unwrap();
    bench.deliver("a.txt", "a2").unwrap();

    let day = day(&bench, &before);
    assert_eq!(bench.read(&format!("versions/{day}/a.txt")), "a1");
    assert_eq!(bench.read("b.txt"), "b1");
    let both = ["a.txt", "b.txt"].map(str::to_owned).to_vec();
    assert_eq!(bench.sets(), [both.clone(), both.clone(), both.clone()]);

    bench.deliver("b.txt", "b2").unwrap();
    assert_eq!(names(&bench.element().join("versions").join(&day)), ["a.txt", "b.txt"]);
    assert_eq!(bench.read(&format!("versions/{day}/b.txt")), "b1");
    bench.deliver("a.txt", "a3").unwrap();
    assert_eq!(bench.read(&format!("versions/{day}-2/a.txt")), "a2");
    assert_eq!(bench.read("a.txt"), "a3");
    assert_eq!(bench.sets(), [both.clone(), both.clone(), both]);
}

/// Where the listing says each row's file is, from the element, by row id.
fn located(bench: &Bench) -> Vec<Option<String>> {
    let rows = bench.rig.store.deliverables("demo", false).unwrap();
    let element = format!("{}/", bench.element().display());
    deliver::locate(&bench.ctx, rows)
        .unwrap()
        .into_iter()
        .map(|row| row.path.map(|path| path.strip_prefix(&element).unwrap().to_owned()))
        .collect()
}

fn opened(bench: &Bench, id: i64) -> Result<String, Error> {
    let mut text = String::new();
    let mut file = deliver::open(&bench.ctx, id)?.file;
    std::io::Read::read_to_string(&mut file, &mut text).unwrap();
    Ok(text)
}

#[test]
fn each_row_opens_its_own_version_the_replaced_ones_of_one_day_too() {
    let bench = Bench::new();
    let ids: Vec<i64> = ["first", "second", "third"]
        .iter()
        .map(|text| bench.deliver("guide.md", text).unwrap().id)
        .collect();
    for (id, text) in ids.iter().zip(["first", "second", "third"]) {
        assert_eq!(opened(&bench, *id).unwrap(), text);
    }
    let day = day(&bench, "first");
    assert_eq!(
        located(&bench),
        [
            Some(format!("versions/{day}/guide.md")),
            Some(format!("versions/{day}-2/guide.md")),
            Some("guide.md".to_owned()),
        ]
    );

    // A version gone by hand: which of the two is left is not guessed, and never the current one.
    fs::remove_file(bench.element().join(format!("versions/{day}/guide.md"))).unwrap();
    for id in &ids[..2] {
        assert!(matches!(opened(&bench, *id), Err(Error::NotFound(_))), "{id}");
    }
    assert_eq!(opened(&bench, ids[2]).unwrap(), "third");
}

#[test]
fn a_file_that_leaves_the_deliverables_is_not_there() {
    let bench = Bench::new();
    let id = bench.deliver("guide.md", "text").unwrap().id;
    let secret = bench.rig.home.join("secret");
    fs::write(&secret, "secret").unwrap();
    let current = bench.element().join("guide.md");
    let gone = |id: i64, what: &str| {
        assert!(matches!(deliver::open(&bench.ctx, id), Err(Error::NotFound(_))), "{what}");
    };

    fs::remove_file(&current).unwrap();
    gone(id, "no file");
    symlink(&secret, &current).unwrap();
    gone(id, "a link out");
    assert_eq!(located(&bench), [None]);
    fs::remove_file(&current).unwrap();
    fs::create_dir(&current).unwrap();
    gone(id, "a folder");
    fs::remove_dir(&current).unwrap();
    assert!(Command::new("mkfifo").arg(&current).status().unwrap().success());
    gone(id, "a pipe");

    // A folder on the way that is a link out.
    let outside = bench.rig.home.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("guide.md"), "secret").unwrap();
    fs::remove_dir_all(bench.element()).unwrap();
    symlink(&outside, bench.element()).unwrap();
    gone(id, "a linked folder");

    // A row the engine never writes: its name is a way out.
    let request = bench.request(&secret);
    let (forged, _) =
        bench.rig.store.record_delivery(&request, "../../../../../secret", 1).unwrap();
    gone(forged.id, "dots");
    gone(999, "no row");
}
