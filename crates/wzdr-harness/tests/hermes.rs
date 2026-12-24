#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The Hermes adapter (plan §10.3, the tests of C32). A made-up installation in a temporary folder: a
//! script that prints a version and a runtime command, a `facts.json` that names an environment whose
//! interpreter is a script of the test's, and X2's fixtures with the two of this card.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use wzdr_core::model::{RunKind, Usage};
use wzdr_core::transcript::{Action, Step};
use wzdr_harness::hermes::{Hermes, MIN_VERSION, STATE_DIR, asks_provider_key, card_home};
use wzdr_harness::steer::{HEADER, INBOX_VAR};
use wzdr_harness::{
    ExitInfo, Harness, HarnessError, HostEnv, LeadContext, ParseState, RoleSpec, RunContext,
    SessionEnd, SessionEvent, Steer,
};
use wzdr_sandbox::{Access, Backend, Mount, SandboxNeeds, SandboxSpec, system_mounts, wrap};

const ID: &str = "local-5f1c9e0a7b3d24865f1c9e0a7b3d24865f1c9e0a7b3d24865f1c9e0a7b3d2486";
const RESUME_LINE: &str = "id=$1 q=$2; shift 2; \"$@\" sessions discard \"$id\" --yes >&2; exec \"$@\" chat --resume \"$id\" --query-file \"$q\" --format stream-json --source tool";
/// The eight settings of §10.3, key and value as the line holds them (the test's own list).
const EIGHT: [(&str, &str); 8] = [
    ("terminal.backend", "local"),
    ("memory.memory_enabled", "false"),
    ("memory.user_profile_enabled", "false"),
    ("agent.disabled_toolsets", "'[\"skills\", \"memory\"]'"),
    ("terminal.client_env_passthrough", "'[\"WZDR_INBOX\"]'"),
    ("plugins.enabled", "'[\"wzdr-steer\"]'"),
    ("security.protected_instruction_files", "false"),
    ("auxiliary.title_generation.enabled", "false"),
];

/// A made-up installation of Hermes, and a home of the tool.
struct Rig {
    dir: tempfile::TempDir,
    host: HostEnv,
    /// The folder that holds the three folders of the installation.
    root: PathBuf,
    bootstrap: String,
}

impl Rig {
    fn new() -> Rig {
        Rig::with_version(MIN_VERSION)
    }

    fn with_version(version: &str) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("hermes-install");
        for folder in ["hermes-agent", "installs", "tools"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let bootstrap = format!(
            "import os, sys, runpy; sys.path.insert(0, '{}'); runpy.run_module('hermes_cli.main')",
            root.join("hermes-agent").display()
        );
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let words = serde_json::json!(["/launcher/python", "-I", "-c", bootstrap]);
        script(
            &bin.join("hermes"),
            &format!(
                "case \"$1\" in\n--version) echo 'Hermes Agent v{version} (2026.9.24) · stable'; \
                 echo 'Install directory: {root}/hermes-agent';;\n--print-runtime-command) \
                 cat <<'END_OF_WORDS'\n{words}\nEND_OF_WORDS\n;;\nesac\n",
                root = root.display()
            ),
        );
        let home = dir.path().join("wzdr-home");
        let host = HostEnv {
            home,
            self_exe: PathBuf::from("/usr/local/bin/wzdr"),
            path: vec![bin],
            program_override: None,
            auth_mode: None,
        };
        let rig = Rig { dir, host, root, bootstrap };
        rig.commit("key-b", "exit 0\n");
        rig.log_in();
        rig
    }

    /// The tool's home with a configuration and a key, then the adapter's own login, run.
    fn log_in(&self) {
        let tool = self.tool_home();
        fs::create_dir_all(&tool).unwrap();
        fs::write(tool.join("config.yaml"), "model: made-up\n").unwrap();
        fs::write(tool.join(".env"), "A_KEY=made-up\n").unwrap();
        assert!(self.run_login().success());
    }

    /// The login's line, run as `wzdr harness login hermes` runs it.
    fn run_login(&self) -> ExitStatus {
        let login = Hermes.login(&self.host).unwrap();
        Command::new(&login.program)
            .args(&login.args)
            .envs(login.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .status()
            .unwrap()
    }

    fn settings_sum(&self) -> PathBuf {
        self.host.home.join(STATE_DIR).join("settings.sum")
    }

    fn tool_home(&self) -> PathBuf {
        self.host.home.join(STATE_DIR).join("home")
    }

    /// An environment committed under `installs/<key>`, its interpreter a script of this body.
    fn commit(&self, key: &str, body: &str) -> PathBuf {
        let environment = self.root.join("installs").join(key).join("environments/e1/venv");
        fs::create_dir_all(environment.join("bin")).unwrap();
        script(&environment.join("bin/python"), body);
        self.name(key, &environment);
        environment.join("bin/python")
    }

    /// A `facts.json` that names `environment`.
    fn name(&self, key: &str, environment: &Path) {
        let folder = self.root.join("installs").join(key);
        fs::create_dir_all(&folder).unwrap();
        let facts = serde_json::json!({
            "packages": { "venv": { "environment": environment } },
            "schema": 1
        });
        fs::write(folder.join("facts.json"), facts.to_string()).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn interpreter(&self, key: &str) -> PathBuf {
        self.root.join("installs").join(key).join("environments/e1/venv/bin/python")
    }

    fn run(&self, resume: Option<&str>, sandboxed: bool) -> RunContext {
        let run_dir = self.path("runs/42");
        fs::create_dir_all(run_dir.join("steer")).unwrap();
        RunContext {
            run: 42,
            card: 7,
            kind: RunKind::Work,
            role: RoleSpec {
                name: "worker".to_owned(),
                instance: 1,
                model: Some("made-up-model".to_owned()),
                effort: None,
                prompt: "Be helpful.".to_owned(),
            },
            workdir: self.path("work"),
            run_dir: run_dir.clone(),
            context_dir: run_dir.join("context"),
            first_message: "Implement the card.".to_owned(),
            resume: resume.map(str::to_owned),
            sandboxed,
            env: vec![("WZDR_CARD".to_owned(), "7".to_owned())],
        }
    }
}

/// An executable script, written and made executable by a child: a test process that held it open for
/// writing would hand that descriptor to whatever another thread forks, and running the script would
/// then answer « Text file busy » — which the adapter reads as no program.
fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut child = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(format!("#!/bin/sh\n{body}").as_bytes()).unwrap();
    assert!(child.wait().unwrap().success(), "cannot write {}", path.display());
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn env_of(needs: &SandboxNeeds, name: &str) -> Option<String> {
    needs.env.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone())
}

fn mount_of<'a>(needs: &'a SandboxNeeds, path: &Path) -> Option<&'a Mount> {
    needs.mounts.iter().find(|mount| mount.host == path)
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hermes").join(name);
    fs::read_to_string(path).unwrap()
}

fn play_text(text: &str) -> (Vec<SessionEvent>, ParseState) {
    let mut state = ParseState::new();
    let events = text.lines().flat_map(|line| Hermes.parse(line, &mut state)).collect();
    (events, state)
}

fn play(name: &str) -> (Vec<SessionEvent>, ParseState) {
    play_text(&fixture(name))
}

fn exit(code: i32) -> ExitInfo {
    ExitInfo { code: Some(code), signal: None }
}

#[test]
fn t01_probe_says_each_missing_piece_in_its_own_sentence() {
    // No program.
    let none = Rig::new();
    let mut host = none.host.clone();
    host.path.clear();
    let probe = Hermes.probe(&host);
    assert_eq!((probe.available, probe.version), (false, None));
    assert!(probe.detail.contains("no `hermes` program"), "{}", probe.detail);

    // Too old a version.
    let old = Rig::with_version("0.23.5");
    let probe = Hermes.probe(&old.host);
    assert!(!probe.available);
    assert_eq!(probe.version.as_deref(), Some("0.23.5"));
    assert_eq!(probe.detail, "unavailable: needs 0.23.6");
    assert_eq!(MIN_VERSION, "0.23.6");
    // A newer one passes.
    assert!(Hermes.probe(&Rig::with_version("0.24.0").host).available);

    // No committed environment: the key names one that is not there.
    let none = Rig::new();
    none.name("key-b", &none.path("not/here/venv"));
    let probe = Hermes.probe(&none.host);
    assert!(!probe.available);
    assert!(probe.detail.contains("no committed environment"), "{}", probe.detail);
    // An environment that exists but does not lie under `installs` is not taken either.
    let outside = none.path("elsewhere/venv");
    fs::create_dir_all(outside.join("bin")).unwrap();
    script(&outside.join("bin/python"), "");
    none.name("key-b", &outside);
    assert!(Hermes.probe(&none.host).detail.contains("no committed environment"));

    // Two keys, the first by name naming an environment that does not exist: the other is taken.
    let two = Rig::new();
    two.name("key-a", &two.path("not/here/venv"));
    assert!(Hermes.probe(&two.host).available);
    let login = Hermes.login(&two.host).unwrap();
    assert!(login.args.contains(&two.interpreter("key-b").to_string_lossy().into_owned()));

    // The tool's home without a credential: the login's sentence.
    let rig = Rig::new();
    fs::remove_file(rig.tool_home().join(".env")).unwrap();
    let probe = Hermes.probe(&rig.host);
    assert!(!probe.available);
    assert_eq!(probe.version.as_deref(), Some(MIN_VERSION));
    assert!(probe.detail.ends_with("run `wzdr harness login hermes`"), "{}", probe.detail);
    // `auth.json` is a credential file too.
    fs::write(rig.tool_home().join("auth.json"), "{}").unwrap();
    assert!(Hermes.probe(&rig.host).available);

    // Everything there.
    let probe = Hermes.probe(&Rig::new().host);
    assert_eq!((probe.available, probe.version.as_deref()), (true, Some(MIN_VERSION)));
}

#[test]
fn t02_run_needs_mounts_the_installation_and_the_cards_own_folders() {
    let rig = Rig::new();
    let run = rig.run(None, true);
    let needs = Hermes.run_needs(&run, &rig.host).unwrap();
    let state = card_home(&rig.host, 7);
    assert_eq!(state, rig.host.home.join("harness/hermes/cards/card-7"));

    for folder in ["hermes-agent", "installs", "tools"] {
        let path = rig.root.join(folder);
        let mount = mount_of(&needs, &path).unwrap_or_else(|| panic!("no mount of {folder}"));
        assert_eq!((&mount.guest, mount.access), (&path, Access::ReadOnly));
    }
    // Never the folder that holds them: it is also the user's home of Hermes.
    assert!(mount_of(&needs, &rig.root).is_none());
    let harness = run.run_dir.join("harness");
    assert_eq!(mount_of(&needs, &harness).unwrap().access, Access::ReadOnly);
    for folder in ["home", "istate"] {
        let mount = mount_of(&needs, &state.join(folder)).unwrap();
        assert_eq!((&mount.guest, mount.access), (&state.join(folder), Access::ReadWrite));
    }
    assert!(needs.network);
    assert_eq!(env_of(&needs, "HERMES_HOME"), Some(state.join("home").display().to_string()));
    assert_eq!(
        env_of(&needs, "HERMES_INSTALL_STATE_DIR"),
        Some(state.join("istate").display().to_string())
    );
    assert_eq!(env_of(&needs, "HERMES_DISABLE_LAZY_INSTALLS"), Some("1".to_owned()));
    // The engine's two, not the adapter's: the sandbox refuses the same path twice.
    assert!(mount_of(&needs, &run.run_dir.join("steer")).is_none());
    assert_eq!(env_of(&needs, INBOX_VAR), None);
    assert_eq!(env_of(&needs, "HERMES_GATEWAY_LOCK_DIR"), None, "a run in the sandbox has none");
    assert!(!state.join("locks").exists());

    // With the engine's two added, the whole list passes the sandbox's own check.
    let mut mounts = system_mounts();
    mounts.extend(needs.mounts.iter().cloned());
    let (work, steer) = (rig.path("work"), run.run_dir.join("steer"));
    fs::create_dir_all(&work).unwrap();
    mounts.extend([
        Mount { host: work.clone(), guest: work.clone(), access: Access::ReadWrite },
        Mount { host: steer.clone(), guest: steer, access: Access::ReadWrite },
    ]);
    let tmp = rig.path("tmp");
    fs::create_dir_all(&tmp).unwrap();
    let mut env = needs.env.clone();
    env.push((INBOX_VAR.to_owned(), run.run_dir.join("steer/inbox").display().to_string()));
    let spec = SandboxSpec {
        mounts,
        masks: Vec::new(),
        tmp,
        home: PathBuf::from("/home/agent"),
        env,
        network: true,
        chdir: work,
    };
    let backend =
        Backend::Bubblewrap { program: PathBuf::from("/usr/bin/bwrap"), version: "0".into() };
    let scratch = rig.path("scratch");
    fs::create_dir_all(&scratch).unwrap();
    wrap(&backend, &spec, Path::new("/bin/true"), &[], &scratch).unwrap();

    // Without a sandbox: the same, and a fourth variable naming the folder `locks`, which exists.
    let bare = Hermes.run_needs(&rig.run(None, false), &rig.host).unwrap();
    assert_eq!(bare.mounts, needs.mounts);
    assert_eq!(
        env_of(&bare, "HERMES_GATEWAY_LOCK_DIR"),
        Some(state.join("locks").display().to_string())
    );
    assert!(state.join("locks").is_dir());
    assert_eq!(bare.env.len(), needs.env.len() + 1);
}

#[test]
fn t03_a_cards_home_is_made_once_and_follows_the_tools_by_what_changed() {
    let rig = Rig::new();
    fs::write(rig.tool_home().join("auth.json"), "{\"providers\": {}}").unwrap();
    let run = rig.run(None, true);
    let home = card_home(&rig.host, 7).join("home");

    Hermes.run_needs(&run, &rig.host).unwrap();
    for (name, content) in [
        ("config.yaml", "model: made-up\n"),
        (".env", "A_KEY=made-up\n"),
        ("auth.json", "{\"providers\": {}}"),
    ] {
        assert_eq!(fs::read_to_string(home.join(name)).unwrap(), content, "{name}");
        assert_eq!(mode(&home.join(name)), 0o600, "{name}");
    }
    let plugin = home.join("plugins/wzdr-steer");
    assert!(fs::read_to_string(plugin.join("plugin.yaml")).unwrap().contains("wzdr-steer"));
    assert!(fs::read_to_string(plugin.join("__init__.py")).unwrap().contains("register"));

    // A credential the card's own sessions renewed is kept while the tool's did not move.
    fs::write(home.join("auth.json"), "{\"renewed\": true}").unwrap();
    fs::write(home.join("config.yaml"), "model: chosen-by-the-card\n").unwrap();
    Hermes.run_needs(&run, &rig.host).unwrap();
    assert_eq!(fs::read_to_string(home.join("auth.json")).unwrap(), "{\"renewed\": true}");
    assert_eq!(
        fs::read_to_string(home.join("config.yaml")).unwrap(),
        "model: chosen-by-the-card\n"
    );

    // The tool's key changed: that file is copied again, and the others are left.
    fs::write(rig.tool_home().join(".env"), "A_KEY=replaced\n").unwrap();
    Hermes.run_needs(&run, &rig.host).unwrap();
    assert_eq!(fs::read_to_string(home.join(".env")).unwrap(), "A_KEY=replaced\n");
    assert_eq!(mode(&home.join(".env")), 0o600);
    assert_eq!(fs::read_to_string(home.join("auth.json")).unwrap(), "{\"renewed\": true}");
    assert_eq!(
        fs::read_to_string(home.join("config.yaml")).unwrap(),
        "model: chosen-by-the-card\n"
    );
    // And again: the new sum is the one recorded.
    fs::write(home.join(".env"), "A_KEY=the-card's\n").unwrap();
    Hermes.run_needs(&run, &rig.host).unwrap();
    assert_eq!(fs::read_to_string(home.join(".env")).unwrap(), "A_KEY=the-card's\n");

    // The prompt's file is written again at each call.
    let prompt = run.run_dir.join("harness/prompt.md");
    fs::write(&prompt, "stale").unwrap();
    Hermes.run_needs(&run, &rig.host).unwrap();
    assert_ne!(fs::read_to_string(&prompt).unwrap(), "stale");
    // The plug-in too.
    fs::write(plugin.join("__init__.py"), "# edited").unwrap();
    Hermes.run_needs(&run, &rig.host).unwrap();
    assert!(fs::read_to_string(plugin.join("__init__.py")).unwrap().contains("register"));
}

#[test]
fn t04_a_new_session_is_the_interpreters_and_a_resumed_one_is_a_shells() {
    let rig = Rig::new();
    let interpreter = rig.interpreter("key-b").to_string_lossy().into_owned();
    let prompt = rig.path("runs/42/harness/prompt.md").to_string_lossy().into_owned();

    let new = Hermes.launch(&rig.run(None, true), &rig.host).unwrap();
    assert_eq!(new.program, rig.interpreter("key-b"));
    let expected: Vec<String> = [
        "-I",
        "-c",
        rig.bootstrap.as_str(),
        "chat",
        "--query-file",
        prompt.as_str(),
        "--format",
        "stream-json",
        "--source",
        "tool",
        "--yolo",
        "-m",
        "made-up-model",
    ]
    .map(str::to_owned)
    .into();
    assert_eq!(new.args, expected);
    assert!(new.stdin.is_empty());
    // No model named by the role: no `-m`.
    let mut unnamed = rig.run(None, true);
    unnamed.role.model = None;
    let spec = Hermes.launch(&unnamed, &rig.host).unwrap();
    assert!(!spec.args.iter().any(|arg| arg == "-m"));
    assert!(spec.args.iter().any(|arg| arg == "--yolo"));

    let resumed = Hermes.launch(&rig.run(Some(ID), true), &rig.host).unwrap();
    assert_eq!(resumed.program, PathBuf::from("/bin/sh"));
    let expected: Vec<String> = [
        "-c",
        RESUME_LINE,
        "sh",
        ID,
        prompt.as_str(),
        interpreter.as_str(),
        "-I",
        "-c",
        rig.bootstrap.as_str(),
    ]
    .map(str::to_owned)
    .into();
    assert_eq!(resumed.args, expected);
    // The id is nowhere in the line itself, nor is the file.
    assert!(!resumed.args[1].contains(ID) && !resumed.args[1].contains("prompt.md"));
    for flag in ["--yolo", "-m"] {
        assert!(!resumed.args.iter().any(|arg| arg == flag), "{flag}");
    }

    // Not logged in: the sentence of the login.
    fs::remove_dir_all(rig.tool_home()).unwrap();
    let error = Hermes.launch(&rig.run(None, true), &rig.host).unwrap_err();
    assert!(
        matches!(error, HarnessError::NotLoggedIn(ref text) if text.contains("wzdr harness login hermes"))
    );
}

#[test]
fn t05_the_prompts_file_holds_the_roles_prompt_and_the_message() {
    let rig = Rig::new();
    let prompt = rig.path("runs/42/harness/prompt.md");
    Hermes.run_needs(&rig.run(None, true), &rig.host).unwrap();
    assert_eq!(fs::read_to_string(&prompt).unwrap(), "Be helpful.\n\nImplement the card.");

    let mut nudge = rig.run(Some(ID), true);
    nudge.first_message = "Go on.".to_owned();
    Hermes.run_needs(&nudge, &rig.host).unwrap();
    assert_eq!(fs::read_to_string(&prompt).unwrap(), "Go on.");

    // A role with no prompt: the message alone, no blank line before it.
    let mut bare = rig.run(None, true);
    bare.role.prompt = String::new();
    Hermes.run_needs(&bare, &rig.host).unwrap();
    assert_eq!(fs::read_to_string(&prompt).unwrap(), "Implement the card.");
}

#[test]
fn t06_parse_reads_the_tool_the_id_the_counts_and_the_end_of_the_turn() {
    let expected = |answer: &str, input, output, cache_read| {
        vec![
            SessionEvent::Step(Step::Does {
                id: "call_1".to_owned(),
                action: Action::runs("echo hello", None),
            }),
            SessionEvent::Step(Step::Answers {
                id: "call_1".to_owned(),
                output: answer.to_owned(),
                ok: true,
            }),
            SessionEvent::Step(Step::Says { text: "\n\nDone.".to_owned(), more: false }),
            SessionEvent::Started { session: ID.to_owned() },
            SessionEvent::Usage(Usage {
                input_tokens: input,
                output_tokens: output,
                cache_read_tokens: cache_read,
                cache_write_tokens: 0,
                cost_usd: None,
            }),
            SessionEvent::TurnEnded { ok: true },
        ]
    };
    let (events, state) = play("ok.jsonl");
    // The input Hermes counts holds the cache (8450 + 31 is its total): the board's does not.
    assert_eq!(events, expected("hello", 8450 - 1664, 31, 1664));
    assert_eq!(state.session.as_deref(), Some(ID));
    assert_eq!(state.turns, 1);
    // A tool's result that carries a message of the board tells both.
    let (events, _) = play("steer.jsonl");
    let answer = format!(
        "hello\n\n{HEADER}\nStop after this step: the card is frozen.\n\nA second message, on two \
         lines\nits second line"
    );
    assert_eq!(events, expected(&answer, 40, 20, 0));
    assert!(fixture("steer.jsonl").contains(HEADER));
    // Standard error is another parser's: a line of it, come to standard output, is nothing.
    let mut state = ParseState::new();
    for line in [format!("Session: {ID}"), String::new(), format!("session_id: {ID}")] {
        assert!(Hermes.parse(&line, &mut state).is_empty());
    }
    assert_eq!(state.session, None);
}

#[test]
fn t06_standard_error_gives_the_id_as_soon_as_hermes_prints_it() {
    // The recorded standard error of a real launch (the plan of I3's measure of the adapter, X2):
    // the id when the session is made — before the first tool call —, an empty line, then the id in
    // another shape. A resumed launch prints the discard's answer there too. No paid run is needed:
    // the lines are the record's.
    let mut state = ParseState::new();
    let events = Hermes.parse_stderr(&format!("Session: {ID}\n"), &mut state);
    assert_eq!(events, vec![SessionEvent::Started { session: ID.to_owned() }]);
    assert_eq!(state.session.as_deref(), Some(ID));
    for line in ["", &format!("session_id: {ID}"), "Discarded 5f1c9e0a7b3d2486"] {
        assert!(Hermes.parse_stderr(line, &mut state).is_empty(), "`{line}`");
    }
    assert_eq!(state.session.as_deref(), Some(ID), "the first id is kept");
    // The id is one word: a line with none, or with two, says nothing.
    let mut fresh = ParseState::new();
    for line in ["Session: \n", "Session: two words\n", "Session:"] {
        assert!(Hermes.parse_stderr(line, &mut fresh).is_empty(), "`{line}`");
    }
    assert_eq!(fresh.session, None);
}

#[test]
fn a_cache_counted_beside_the_input_is_left_there() {
    let line = r#"{"type":"result","exit_code":0,"tokens":{"input":10,"output":5,"total":115,"cache_read":90,"cache_write":10}}"#;
    let mut state = ParseState::new();
    Hermes.parse(line, &mut state);
    let usage = &state.usage;
    assert_eq!(
        (usage.input_tokens, usage.cache_read_tokens, usage.cache_write_tokens),
        (10, 90, 10)
    );
}

#[test]
fn an_answer_is_told_without_its_json_even_when_hermes_cut_it() {
    let told = |name: &str, output: &str| {
        let line = serde_json::json!({
            "type": "tool_result", "name": name, "tool_call_id": "c", "output": output, "is_error": false,
        });
        let events = Hermes.parse(&line.to_string(), &mut ParseState::new());
        let [SessionEvent::Step(Step::Answers { output, ok, .. })] = events.as_slice() else {
            panic!("{events:?}")
        };
        (output.clone(), *ok)
    };
    let failed = r#"{"output": "1 failed\nend", "exit_code": 1, "error": null}"#;
    assert_eq!(told("terminal", failed), ("1 failed\nend".to_owned(), false));
    let silent = r#"{"output": "", "exit_code": 0, "error": null}"#;
    assert_eq!(told("terminal", silent), (String::new(), true));
    assert_eq!(
        told("terminal", r#"{"error": "no such tool"}"#),
        ("no such tool".to_owned(), false)
    );
    assert_eq!(told("write_file", r#"{"bytes_written": 12}"#), (String::new(), true));
    assert_eq!(told("later", "a plain answer"), ("a plain answer".to_owned(), true));
    // Cut at 5 000 characters, wherever it falls: in a word, or in the middle of an escape.
    for cut in [
        r#"{"output": "one\ntwo..."#,
        r#"{"output": "one\ntwo\..."#,
        r#"{"output": "one\ntwo\u00..."#,
    ] {
        assert_eq!(told("terminal", cut), ("one\ntwo".to_owned(), true), "{cut}");
    }
}

#[test]
fn a_reply_that_did_not_come_by_pieces_is_told_from_the_last_line() {
    let line = r#"{"type":"result","exit_code":0,"text":"Done.","tokens":{}}"#;
    let events = Hermes.parse(line, &mut ParseState::new());
    assert!(events.contains(&SessionEvent::Step(Step::Says { text: "Done.".into(), more: false })));
}

#[test]
fn t07_a_gateway_that_could_not_start_is_the_harnesss_error() {
    let (events, state) = play("gateway-failed.jsonl");
    assert!(!events.iter().any(|event| matches!(event, SessionEvent::Started { .. })));
    assert!(events.contains(&SessionEvent::TurnEnded { ok: false }));
    assert_eq!(state.session, None);
    let line: serde_json::Value =
        serde_json::from_str(fixture("gateway-failed.jsonl").lines().nth(1).unwrap()).unwrap();
    let sentence = line["error"].as_str().unwrap();
    assert!(sentence.starts_with("Gateway could not start"));
    assert_eq!(Hermes.end(&state, exit(1)), SessionEnd::ApiError { detail: sentence.to_owned() });
}

#[test]
fn t08_an_error_is_told_by_its_head_and_a_limit_has_no_reset_instant() {
    let (_, state) = play("auth.jsonl");
    assert_eq!(
        Hermes.end(&state, exit(1)),
        SessionEnd::AuthFailed { detail: "HTTP 401: Incorrect API key provided.".to_owned() }
    );
    let (events, state) = play("limit.jsonl");
    assert!(events.iter().any(|e| matches!(e, SessionEvent::Error(_))));
    assert_eq!(
        Hermes.end(&state, exit(1)),
        SessionEnd::UsageLimit {
            reset_at: None,
            detail: "HTTP 429: Rate limit reached.".to_owned()
        }
    );
    assert_eq!(state.limit_reset_at, None);

    let with = |head: &str| {
        let text =
            fixture("auth.jsonl").replace("HTTP 401: Incorrect", &format!("{head}: Incorrect"));
        let (_, state) = play_text(&text);
        Hermes.end(&state, exit(1))
    };
    assert!(matches!(with("HTTP 403"), SessionEnd::AuthFailed { .. }));
    assert!(matches!(with("HTTP 429"), SessionEnd::UsageLimit { .. }));
    assert!(matches!(with("HTTP 402"), SessionEnd::ApiError { .. }));
    assert!(matches!(with("HTTP 500"), SessionEnd::ApiError { .. }));
    // A word of the provider's message is not the head: « 401 » inside it classifies nothing.
    assert!(matches!(with("HTTP 500: HTTP 401"), SessionEnd::ApiError { .. }));
    // Nor is a word of the agent's text.
    let text = fixture("ok.jsonl").replace("\"text\": \"Done.\"", "\"text\": \"HTTP 401: nope\"");
    let (_, state) = play_text(&text);
    assert_eq!(Hermes.end(&state, exit(0)), SessionEnd::Completed);
}

#[test]
fn t09_a_line_that_is_not_readable_is_no_event() {
    let mut state = ParseState::new();
    let cut = &fixture("ok.jsonl").lines().last().unwrap()[..80].to_owned();
    for line in
        ["not json at all", cut, "", "   ", "[1, 2]", "42", "\"x\"", "null", "{}", "{\"type\": 3}"]
    {
        assert!(Hermes.parse(line, &mut state).is_empty(), "{line:?}");
    }
    assert_eq!(state, ParseState::new());
    // A `result` line with the wrong types in its fields is a turn, not a panic.
    let odd = r#"{"type":"result","session_id":5,"exit_code":"x","tokens":[1],"error":7}"#;
    let events = Hermes.parse(odd, &mut state);
    assert!(events.contains(&SessionEvent::TurnEnded { ok: false }));
}

#[test]
fn t10_the_end_is_told_in_the_order_written() {
    let (_, state) = play("ok.jsonl");
    assert_eq!(Hermes.end(&state, exit(0)), SessionEnd::Completed);
    assert!(matches!(
        Hermes.end(&state, ExitInfo { code: None, signal: Some(15) }),
        SessionEnd::Crashed { .. }
    ));
    assert!(matches!(Hermes.end(&state, exit(1)), SessionEnd::Crashed { .. }));
    // Nothing played: a process that said nothing is a crash, whatever its code.
    assert!(matches!(Hermes.end(&ParseState::new(), exit(0)), SessionEnd::Crashed { .. }));

    let (_, state) = play("input-required.jsonl");
    assert_eq!(
        Hermes.end(&state, exit(3)),
        SessionEnd::Blocked {
            tool: "input".to_owned(),
            reason:
                "Input required; detached without cancelling. Resume this session interactively."
                    .to_owned()
        }
    );
    let (_, state) = play("paused.jsonl");
    let SessionEnd::Blocked { tool, reason } = Hermes.end(&state, exit(3)) else {
        panic!("a paused session is the card's")
    };
    assert_eq!(tool, "session");
    assert!(reason.starts_with("Your message was not sent."), "{reason}");
    // Exit 3 without a line: still the card's, with Hermes's own reason missing.
    assert!(matches!(Hermes.end(&ParseState::new(), exit(3)), SessionEnd::Blocked { .. }));
    // A signal that is not exit 3 is a crash, even after the line.
    assert!(matches!(
        Hermes.end(&state, ExitInfo { code: None, signal: Some(9) }),
        SessionEnd::Crashed { .. }
    ));
}

/// Hermes 0.23.6 ends such a turn with exit 1, before any call of the model.
#[test]
fn a_session_whose_folder_is_gone_is_the_cards_trouble_not_the_harnesss() {
    let ended = |error: &str| {
        let line = serde_json::json!({
            "type": "result", "session_id": "s", "exit_code": 1, "error": error,
        });
        let mut state = ParseState::new();
        Hermes.parse(&line.to_string(), &mut state);
        Hermes.end(&state, exit(1))
    };
    let gone = "⚠️ This chat's working folder no longer exists (/h/review/run-10), so your \
                message was not run.";
    assert_eq!(
        ended(gone),
        SessionEnd::Blocked { tool: "session".to_owned(), reason: gone.to_owned() }
    );
    // By its head alone: the same words further in are another failure.
    let other = "HTTP 500: ⚠️ This chat's working folder no longer exists";
    assert!(matches!(ended(other), SessionEnd::ApiError { .. }));
}

#[test]
fn t11_login_is_one_shell_line_run_as_a_run_is() {
    let rig = Rig::new();
    fs::remove_dir_all(rig.host.home.join(STATE_DIR)).unwrap();
    let login = Hermes.login(&rig.host).unwrap();
    let line = expected_line(true);
    let interpreter = rig.interpreter("key-b").to_string_lossy().into_owned();
    assert_eq!(login.program, PathBuf::from("/bin/sh"));
    let file = rig.settings_sum().display().to_string();
    let sum = login.args[4].clone();
    assert_eq!(
        login.args,
        [
            "-c",
            line.as_str(),
            "sh",
            file.as_str(),
            sum.as_str(),
            interpreter.as_str(),
            "-I",
            "-c",
            rig.bootstrap.as_str()
        ]
    );
    // Never the program found in the path.
    let found = rig.host.path[0].join("hermes").to_string_lossy().into_owned();
    assert!(login.args.iter().all(|arg| !arg.contains(&found)));
    assert!(login.stdin.is_empty());
    let istate = rig.host.home.join("harness/hermes/istate").display().to_string();
    assert_eq!(
        login.env,
        [
            ("HERMES_HOME".to_owned(), rig.tool_home().display().to_string()),
            ("HERMES_INSTALL_STATE_DIR".to_owned(), istate),
            ("HERMES_DISABLE_LAZY_INSTALLS".to_owned(), "1".to_owned()),
        ]
    );
    // Hermes's own choice, then eight `config set`: the removal before them and the sum after.
    assert_eq!(line.matches("config set").count(), 8);
    assert_eq!(line.matches(" && ").count(), 10);

    // The first that fails ends the line with its exit code: an interpreter that fails at its second
    // call is the first `config set`.
    let counted = rig.path("count");
    rig.commit(
        "key-b",
        &format!(
            "n=$(cat '{c}' 2>/dev/null || echo 0); n=$((n+1)); echo $n > '{c}'; \
             echo \"$n $*\" >> '{c}.log'; [ $n -eq 2 ] && exit 7; exit 0\n",
            c = counted.display()
        ),
    );
    assert_eq!(rig.run_login().code(), Some(7));
    assert_eq!(
        fs::read_to_string(&counted).unwrap().trim(),
        "2",
        "the line stopped at the second call"
    );
    let calls = fs::read_to_string(rig.path("count.log")).unwrap();
    assert!(calls.lines().nth(1).unwrap().contains("config set terminal.backend local"), "{calls}");

    // `card_state` is the card's folder under the tool's.
    assert_eq!(
        Hermes.card_state(7, &rig.host),
        Some(rig.host.home.join("harness/hermes/cards/card-7"))
    );
    // No committed environment, no login.
    let bare = Rig::new();
    fs::remove_dir_all(bare.root.join("installs/key-b")).unwrap();
    assert!(Hermes.login(&bare.host).is_none());
    let mut absent = Rig::new().host;
    absent.path.clear();
    assert!(Hermes.login(&absent).is_none());
}

/// The login's line, from the test's own list of settings: `screen` on a home with no provider.
fn expected_line(screen: bool) -> String {
    let mut line = "f=$1 s=$2; shift 2; rm -f -- \"$f\"".to_owned();
    if screen {
        line.push_str(" && \"$@\" model");
    }
    for (key, value) in EIGHT {
        line.push_str(&format!(" && \"$@\" config set {key} {value}"));
    }
    line.push_str(" && printf '%s\\n' \"$s\" > \"$f\"");
    line
}

#[test]
fn t12_the_plugin_is_a_hook_in_standard_python() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugins/hermes");
    let manifest = fs::read_to_string(folder.join("plugin.yaml")).unwrap();
    assert!(manifest.lines().any(|line| line.trim() == "name: wzdr-steer"), "{manifest}");
    let source = fs::read_to_string(folder.join("__init__.py")).unwrap();
    assert_eq!(source.matches("register_hook(").count(), 1);
    assert!(source.contains("register_hook(\"transform_tool_result\""));
    assert!(source.contains(&format!("\"{INBOX_VAR}\"")));
    assert!(source.contains("fcntl.flock"), "a reader takes the writer's lock");
    assert!(source.contains(HEADER));
    // Every `import` is a module of the standard library.
    let standard = [
        "os",
        "sys",
        "json",
        "fcntl",
        "importlib",
        "itertools",
        "errno",
        "time",
        "re",
        "typing",
        "pathlib",
        "threading",
        "io",
        "stat",
        "shutil",
        "tempfile",
        "logging",
        "contextlib",
    ];
    let mut seen = 0;
    for line in source.lines().map(str::trim_start) {
        let module = line.strip_prefix("import ").or_else(|| {
            line.strip_prefix("from ").map(|rest| rest.split(" import").next().unwrap())
        });
        let Some(module) = module else { continue };
        for name in module.split(',') {
            let root = name.trim().split('.').next().unwrap();
            assert!(standard.contains(&root), "`{line}` is not the standard library");
            seen += 1;
        }
    }
    assert!(seen >= 3, "the imports were not read");
}

#[test]
fn t13_the_lead_is_the_users_own_hermes() {
    let rig = Rig::new();
    let lead = |resume: Option<&str>| LeadContext {
        home: rig.host.home.clone(),
        cwd: rig.path("work"),
        prompt: "You are the lead.".to_owned(),
        resume: resume.map(str::to_owned),
        env: vec![
            ("WZDR_URL".to_owned(), "http://127.0.0.1:1".to_owned()),
            ("WZDR_TOKEN".to_owned(), "tok".to_owned()),
        ],
        hook_command: "wzdr lead hook stop".to_owned(),
    };
    let fresh = Hermes.lead(&lead(None), &rig.host).unwrap();
    assert_eq!(fresh.program, rig.host.path[0].join("hermes"));
    assert!(fresh.args.is_empty());
    assert!(!fresh.resumed);
    assert!(fresh.env.iter().any(|(k, v)| k == "WZDR_TOKEN" && v == "tok"));
    assert!(fresh.env.iter().any(|(k, _)| k == "WZDR_URL"));
    assert!(
        fresh.env.contains(&(
            "HERMES_EPHEMERAL_SYSTEM_PROMPT".to_owned(),
            "You are the lead.".to_owned()
        ))
    );
    // Nothing of the tool's home: no variable of Hermes names a home or a state folder.
    assert!(!fresh.env.iter().any(|(name, _)| name.contains("HOME") && name.starts_with("HERMES")));
    assert!(!fresh.env.iter().any(|(name, _)| name == "HERMES_INSTALL_STATE_DIR"));
    assert_eq!(
        fresh.files,
        [(rig.host.home.join("lead/PROMPT.md"), "You are the lead.".to_owned())]
    );

    let resumed = Hermes.lead(&lead(Some(ID)), &rig.host).unwrap();
    assert_eq!(resumed.args, ["--resume", ID]);
    assert!(resumed.resumed);

    let mut absent = rig.host.clone();
    absent.path.clear();
    assert!(matches!(Hermes.lead(&lead(None), &absent), Err(HarnessError::NotInstalled(_))));
}

#[test]
fn t14_a_resumed_command_discards_then_resumes_in_one_shell() {
    let rig = Rig::new();
    let log = rig.path("calls.log");
    let body = |fail_discard: bool| {
        format!(
            "echo \"CALL $*\" >> '{log}'\ncase \"$*\" in\n*'sessions discard'*) echo 'Discarded x'; {fail}\n;;\n\
             *'chat --resume'*) echo '{{\"type\": \"result\", \"session_id\": \"{ID}\", \"exit_code\": 0}}'; exit 5;;\nesac\n",
            log = log.display(),
            fail = if fail_discard { "exit 1" } else { "true" }
        )
    };
    for fail_discard in [false, true] {
        let _ = fs::remove_file(&log);
        rig.commit("key-b", &body(fail_discard));
        let spec = Hermes.launch(&rig.run(Some(ID), true), &rig.host).unwrap();
        let output = Command::new(&spec.program).args(&spec.args).output().unwrap();
        let calls = fs::read_to_string(&log).unwrap();
        let calls: Vec<&str> = calls.lines().collect();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert!(calls[0].ends_with(&format!("sessions discard {ID} --yes")), "{calls:?}");
        assert!(
            calls[1].contains(&format!("chat --resume {ID} --query-file"))
                && calls[1].ends_with("--format stream-json --source tool"),
            "{calls:?}"
        );
        // The first call's words are on standard error, the stream is the second's alone.
        let (out, err) =
            (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(err.contains("Discarded x") && !out.contains("Discarded"), "out {out} err {err}");
        assert_eq!(out.lines().count(), 1);
        assert!(out.contains(ID));
        // The command's exit code is the resume's, whatever the discard answered.
        assert_eq!(output.status.code(), Some(5));
    }
}

/// Not in the plan's list: the plug-in's behaviour on the real `python3`, when the machine has one.
/// The plug-in is the one file of this adapter that is not Rust, and read as text it could drain nothing.
#[test]
fn t15_the_plugin_drains_the_inbox_under_the_session_map() {
    let Some(python) = ["/usr/bin/python3", "/usr/local/bin/python3", "/bin/python3"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
    else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let inbox = dir.path().join("steer/inbox");
    fs::create_dir_all(inbox.parent().unwrap()).unwrap();
    wzdr_harness::steer::append(&inbox, "first").unwrap();
    wzdr_harness::steer::append(&inbox, "second\nover two lines").unwrap();
    // Hermes's own module, made up: a session map, or none.
    let hermes = dir.path().join("fake/agent");
    fs::create_dir_all(&hermes).unwrap();
    fs::write(hermes.join("__init__.py"), "").unwrap();
    fs::write(
        hermes.join("session_client_env.py"),
        "import os, json\ndef bound_client_env():\n    return json.loads(os.environ['MADE_UP_MAP']) \
         if 'MADE_UP_MAP' in os.environ else None\n",
    )
    .unwrap();
    let driver = dir.path().join("driver.py");
    fs::write(
        &driver,
        format!(
            "import importlib.util, sys\nsys.path.insert(0, '{fake}')\nspec = importlib.util.spec_from_file_location('plug', '{plug}')\n\
             m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)\n\
             hooks = []\nclass Ctx:\n    def register_hook(self, name, fn): hooks.append((name, fn))\n\
             m.register(Ctx())\nassert [n for n, _ in hooks] == ['transform_tool_result']\n\
             hook = hooks[0][1]\nprint(repr(hook(tool_name='t', args={{}}, result=sys.argv[1] if sys.argv[1] != 'NONE' else None, extra=1)))\n",
            fake = dir.path().join("fake").display(),
            plug = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugins/hermes/__init__.py").display()
        ),
    )
    .unwrap();
    let run = |result: &str, map: Option<&str>, inbox_env: Option<&Path>| {
        let mut command = Command::new(&python);
        command.arg(&driver).arg(result).env_clear();
        if let Some(map) = map {
            command.env("MADE_UP_MAP", map);
        }
        if let Some(path) = inbox_env {
            command.env(INBOX_VAR, path);
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    // A session is bound and its map lacks the name: the gateway's own environment is not read.
    assert_eq!(run("out", Some("{}"), Some(&inbox)), "None");
    assert!(fs::metadata(&inbox).unwrap().len() > 0);
    // A result that is not a text is left alone, and the inbox with it.
    assert_eq!(
        run("NONE", Some(&format!("{{\"{INBOX_VAR}\": \"{}\"}}", inbox.display())), None),
        "None"
    );
    assert!(fs::metadata(&inbox).unwrap().len() > 0);
    // The session's map names it: the messages follow the result, and the inbox is empty again.
    let map = format!("{{\"{INBOX_VAR}\": \"{}\"}}", inbox.display());
    let delivered = run("out", Some(&map), None);
    assert_eq!(delivered, format!("'out\\n\\n{HEADER}\\nfirst\\n\\nsecond\\nover two lines'"));
    assert_eq!(fs::metadata(&inbox).unwrap().len(), 0);
    assert_eq!(fs::read_dir(inbox.parent().unwrap()).unwrap().count(), 1, "nothing else is left");
    // No session bound: the gateway's own environment.
    wzdr_harness::steer::append(&inbox, "third").unwrap();
    assert_eq!(run("out", None, Some(&inbox)), format!("'out\\n\\n{HEADER}\\nthird'"));
    // Nothing to hand over: the result is left as it is.
    assert_eq!(run("out", None, Some(&inbox)), "None");
}

/// The harness's flags of an adapter are read by the engine: what it declares is what X2 saw.
#[test]
fn t16_capabilities_are_what_x2_proved() {
    let capabilities = Hermes.capabilities();
    assert_eq!(
        (capabilities.steer, capabilities.resume, capabilities.usage, capabilities.needs_network),
        (Steer::InboxFile, true, true, true)
    );
    assert_eq!(Hermes.id(), "hermes");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&Hermes.encode_message("a \"b\"")).unwrap(),
        serde_json::json!({"text": "a \"b\""})
    );
}

/// C45, test 1: a configuration and a key are not enough, the login's sum is needed too.
#[test]
fn t17_a_home_without_the_logins_sum_is_not_available() {
    let rig = Rig::new();
    let written = fs::read(rig.settings_sum()).unwrap();
    fs::remove_file(rig.settings_sum()).unwrap();
    let probe = Hermes.probe(&rig.host);
    assert!(!probe.available);
    assert_eq!(probe.version.as_deref(), Some(MIN_VERSION));
    assert!(probe.detail.ends_with("run `wzdr harness login hermes`"), "{}", probe.detail);

    fs::write(rig.settings_sum(), written).unwrap();
    assert!(Hermes.probe(&rig.host).available);
}

/// C45, test 2: Hermes's screen, which needs a terminal, is run only on a home with no provider.
#[test]
fn t18_the_logins_screen_is_only_for_a_home_without_a_provider() {
    let rig = Rig::new();
    let chosen = Hermes.login(&rig.host).unwrap();
    assert_eq!(chosen.args[1], expected_line(false));
    assert!(!chosen.args[1].contains("model &&"), "{}", chosen.args[1]);
    assert_eq!(chosen.args[1].matches("config set").count(), 8);

    // A configuration alone, or a credential alone, is no provider chosen.
    for missing in ["config.yaml", ".env"] {
        let rig = Rig::new();
        fs::remove_file(rig.tool_home().join(missing)).unwrap();
        let login = Hermes.login(&rig.host).unwrap();
        assert_eq!(login.args[1], expected_line(true), "without {missing}");
    }

    // Run on the home with a provider: the eight calls, and no other.
    let log = rig.path("calls.log");
    rig.commit("key-b", &format!("echo \"$*\" >> '{}'\n", log.display()));
    assert!(rig.run_login().success());
    let calls = fs::read_to_string(&log).unwrap();
    assert_eq!(calls.lines().count(), 8, "{calls}");
    assert!(calls.lines().all(|call| call.contains(" config set ")), "{calls}");
}

/// C45, test 3: the sum speaks for this version's settings alone, and only for a login that ended.
#[test]
fn t19_only_a_whole_login_of_this_versions_settings_makes_the_home_available() {
    let rig = Rig::new();
    fs::write(rig.settings_sum(), "0123456789abcdef-42\n").unwrap();
    assert!(!Hermes.probe(&rig.host).available, "a sum of another list of settings");

    // The fifth `config set` fails: no sum is left, not even the one of the login before.
    assert!(rig.run_login().success());
    assert!(Hermes.probe(&rig.host).available);
    let count = rig.path("count");
    rig.commit(
        "key-b",
        &format!(
            "n=$(cat '{c}' 2>/dev/null || echo 0); n=$((n+1)); echo $n > '{c}'; \
             [ $n -eq 5 ] && exit 7; exit 0\n",
            c = count.display()
        ),
    );
    assert_eq!(rig.run_login().code(), Some(7));
    assert_eq!(fs::read_to_string(&count).unwrap().trim(), "5");
    assert!(!rig.settings_sum().exists());
    assert!(!Hermes.probe(&rig.host).available);
}

#[test]
fn the_key_is_announced_exactly_when_the_login_opens_the_model_screen() {
    let rig = Rig::new();
    let login = Hermes.login(&rig.host).unwrap();
    assert!(!asks_provider_key(&login), "a home with a model and a key: {:?}", login.args);
    fs::remove_file(rig.tool_home().join("config.yaml")).unwrap();
    let login = Hermes.login(&rig.host).unwrap();
    assert!(login.args.iter().any(|arg| arg.contains("\"$@\" model")), "{:?}", login.args);
    assert!(asks_provider_key(&login), "{:?}", login.args);
}
