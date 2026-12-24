#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The Claude Code adapter, offline: hand-written stream lines in the shapes of M4–M6 and M14.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::TempDir;
use wzdr_core::model::{RunKind, Usage};
use wzdr_core::ops::QuotaReading;
use wzdr_core::transcript::{Action, Step};
use wzdr_harness::claude::{ClaudeCode, GUEST_PROGRAM, STATE_DIR, TOKEN_FILE};
use wzdr_harness::{
    CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, ParseState, RoleSpec,
    RunContext, SessionEnd, SessionError, SessionEvent,
};
use wzdr_sandbox::{Access, Mount};

const SESSION: &str = "00000000-0000-4000-8000-000000000001";
const TOKEN: &str = "fixture-long-lived-value";
const CLEAN_EXIT: ExitInfo = ExitInfo { code: Some(0), signal: None };

/// A temporary `WZDR_HOME` with a state folder, and a `claude` file on its search path.
struct Machine {
    dir: TempDir,
    host: HostEnv,
    program: PathBuf,
}

fn machine_in(dir: TempDir) -> Machine {
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    fs::create_dir_all(home.join(STATE_DIR)).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let program = bin.join("claude");
    fs::write(&program, "").unwrap();
    let host = HostEnv {
        home,
        self_exe: bin.join("wzdr"),
        path: vec![bin],
        program_override: None,
        auth_mode: None,
    };
    Machine { dir, host, program }
}

fn machine() -> Machine {
    machine_in(TempDir::new().unwrap())
}

fn state_dir(host: &HostEnv) -> String {
    host.home.join(STATE_DIR).to_string_lossy().into_owned()
}

fn config_env(host: &HostEnv) -> (String, String) {
    ("CLAUDE_CONFIG_DIR".to_owned(), state_dir(host))
}

fn run(role: &str) -> RunContext {
    RunContext {
        run: 42,
        card: 7,
        kind: RunKind::Work,
        role: RoleSpec {
            name: role.to_owned(),
            instance: 1,
            model: Some("opus".to_owned()),
            effort: Some("high".to_owned()),
            prompt: "You are the worker.".to_owned(),
        },
        workdir: PathBuf::from("/work"),
        run_dir: PathBuf::from("/runs/42"),
        context_dir: PathBuf::from("/runs/42/context"),
        first_message: "Do the card.".to_owned(),
        resume: None,
        sandboxed: true,
        env: vec![("WZDR_CARD".to_owned(), "7".to_owned())],
    }
}

fn launch(run: &RunContext, host: &HostEnv) -> CommandSpec {
    ClaudeCode.launch(run, host).unwrap()
}

/// The argument that follows `flag`.
fn value_of<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args.iter().position(|a| a == flag).unwrap_or_else(|| panic!("no {flag}: {args:?}"));
    &args[at + 1]
}

fn fixture(name: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/claude").join(name);
    fs::read_to_string(path).unwrap().lines().map(str::to_owned).collect()
}

/// The first line of a fixture of the given `type`.
fn line_of(name: &str, kind: &str) -> Value {
    fixture(name)
        .iter()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|line| line["type"] == kind)
        .unwrap()
}

fn replay(name: &str) -> (Vec<SessionEvent>, ParseState) {
    let mut state = ParseState::new();
    let events = fixture(name).iter().flat_map(|line| ClaudeCode.parse(line, &mut state)).collect();
    (events, state)
}

fn usage_of(result: &Value) -> Usage {
    let count = |name: &str| result["usage"][name].as_u64().unwrap();
    Usage {
        input_tokens: count("input_tokens"),
        output_tokens: count("output_tokens"),
        cache_read_tokens: count("cache_read_input_tokens"),
        cache_write_tokens: count("cache_creation_input_tokens"),
        cost_usd: result["total_cost_usd"].as_f64(),
    }
}

#[test]
fn t01_launch_fresh_gives_the_exact_arguments_and_the_first_message() {
    let m = machine();
    let spec = launch(&run("worker"), &m.host);

    let session = value_of(&spec.args, "--session-id").to_owned();
    assert!(is_uuid_v4(&session), "{session}");
    let settings = value_of(&spec.args, "--settings").to_owned();
    assert!(serde_json::from_str::<Value>(&settings).unwrap().is_object());
    let tools = "Bash,Read,Edit,Write,Glob,Grep";
    let expected = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--session-id",
        &session,
        "--permission-mode",
        "bypassPermissions",
        "--strict-mcp-config",
        "--append-system-prompt",
        "You are the worker.",
        "--model",
        "opus",
        "--effort",
        "high",
        "--tools",
        tools,
        "--allowedTools",
        tools,
        "--disable-slash-commands",
        "--settings",
        &settings,
    ];
    assert_eq!(spec.args, expected);
    assert_eq!(spec.program, PathBuf::from(GUEST_PROGRAM));
    assert_eq!(spec.env, vec![("WZDR_CARD".to_owned(), "7".to_owned()), config_env(&m.host)]);

    let stdin = String::from_utf8(spec.stdin).unwrap();
    assert_eq!(stdin.matches('\n').count(), 1);
    assert!(stdin.ends_with('\n'));
    assert_eq!(
        serde_json::from_str::<Value>(&stdin).unwrap(),
        json!({ "type": "user", "message": { "role": "user", "content": "Do the card." } })
    );

    // Each session has its own id.
    let again = launch(&run("worker"), &m.host);
    assert_ne!(value_of(&again.args, "--session-id"), session);

    // A role without model nor effort passes neither flag.
    let mut plain = run("worker");
    plain.role.model = None;
    plain.role.effort = None;
    let args = launch(&plain, &m.host).args;
    assert!(!args.iter().any(|a| a == "--model" || a == "--effort"), "{args:?}");
}

fn is_uuid_v4(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
        && groups.iter().all(|g| g.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
        && groups[2].starts_with('4')
        && groups[3].starts_with(['8', '9', 'a', 'b'])
}

#[test]
fn t02_launch_resumed_resumes_and_names_no_new_session() {
    let m = machine();
    let mut resumed = run("worker");
    resumed.resume = Some(SESSION.to_owned());
    let args = launch(&resumed, &m.host).args;

    assert_eq!(value_of(&args, "--resume"), SESSION);
    assert!(!args.iter().any(|a| a == "--session-id"), "{args:?}");
}

#[test]
fn t03_without_a_sandbox_the_mode_is_auto_and_the_program_is_the_host_one() {
    let m = machine();
    let mut bare = run("worker");
    bare.sandboxed = false;
    let spec = launch(&bare, &m.host);

    assert_eq!(value_of(&spec.args, "--permission-mode"), "auto");
    assert_eq!(spec.program, m.program);
    // Never the user's own configuration, sandbox or not.
    assert!(spec.env.contains(&config_env(&m.host)));
}

#[test]
fn t04_token_file_mode_passes_the_token_in_the_environment_only() {
    let mut m = machine();
    m.host.auth_mode = Some("token_file".to_owned());

    // The state folder is there, the token file is not.
    let missing = ClaudeCode.launch(&run("worker"), &m.host);
    assert!(matches!(missing, Err(HarnessError::NotLoggedIn(_))), "{missing:?}");

    fs::write(m.host.home.join(TOKEN_FILE), format!("{TOKEN}\n")).unwrap();
    let spec = launch(&run("worker"), &m.host);
    assert!(spec.env.contains(&("CLAUDE_CODE_OAUTH_TOKEN".to_owned(), TOKEN.to_owned())));
    assert!(!spec.args.iter().any(|a| a.contains(TOKEN)), "{:?}", spec.args);
    assert!(!String::from_utf8(spec.stdin).unwrap().contains(TOKEN));

    // In the default mode the file is left alone.
    m.host.auth_mode = None;
    let spec = launch(&run("worker"), &m.host);
    assert!(!spec.env.iter().any(|(name, _)| name == "CLAUDE_CODE_OAUTH_TOKEN"));
}

#[test]
fn t05_the_sandbox_gets_the_binary_the_state_folder_and_the_network() {
    let m = machine();
    // The installed program is a link to a versioned binary: the binary is mounted.
    let binary = m.dir.path().join("claude-2");
    fs::write(&binary, "").unwrap();
    fs::remove_file(&m.program).unwrap();
    symlink(&binary, &m.program).unwrap();

    let needs = ClaudeCode.sandbox_needs(&m.host);
    let state = m.host.home.join(STATE_DIR);
    assert_eq!(
        needs.mounts,
        vec![
            Mount {
                host: fs::canonicalize(&binary).unwrap(),
                guest: PathBuf::from(GUEST_PROGRAM),
                access: Access::ReadOnly,
            },
            Mount { host: state.clone(), guest: state, access: Access::ReadWrite },
        ]
    );
    assert_eq!(needs.env, vec![config_env(&m.host)]);
    assert!(needs.network);
}

#[test]
fn t06_one_turn_gives_its_events_and_completes() {
    let (events, state) = replay("one-turn.jsonl");
    let expected = usage_of(&line_of("one-turn.jsonl", "result"));

    assert_eq!(
        events,
        vec![
            SessionEvent::Started { session: SESSION.to_owned() },
            SessionEvent::Step(Step::Does {
                id: "t1".to_owned(),
                action: Action::runs("make check", Some("Run the checks")),
            }),
            SessionEvent::Step(Step::Answers {
                id: "t1".to_owned(),
                output: "ok".to_owned(),
                ok: true,
            }),
            SessionEvent::Step(Step::Says { text: "Done.".to_owned(), more: false }),
            SessionEvent::Usage(expected.clone()),
            SessionEvent::TurnEnded { ok: true },
        ]
    );
    assert_eq!(state.usage, expected);
    assert_eq!(ClaudeCode.end(&state, CLEAN_EXIT), SessionEnd::Completed);

    // The same stream, ended by a signal or a failing code, is no completion.
    for exit in [
        ExitInfo { code: None, signal: Some(9) },
        ExitInfo { code: Some(0), signal: Some(9) },
        ExitInfo { code: Some(1), signal: None },
    ] {
        let end = ClaudeCode.end(&state, exit);
        assert!(matches!(end, SessionEnd::Crashed { .. }), "{exit:?}: {end:?}");
    }
    // Neither is a clean exit before any turn.
    let end = ClaudeCode.end(&ParseState::new(), CLEAN_EXIT);
    assert!(matches!(end, SessionEnd::Crashed { .. }), "{end:?}");
}

#[test]
fn t07_the_second_turn_s_usage_replaces_the_first() {
    let (events, state) = replay("two-turns.jsonl");
    let last = fixture("two-turns.jsonl").pop().unwrap();
    let last = usage_of(&serde_json::from_str(&last).unwrap());

    let count = |wanted: fn(&SessionEvent) -> bool| events.iter().filter(|e| wanted(e)).count();
    assert_eq!(count(|e| matches!(e, SessionEvent::Started { .. })), 1, "init comes at each turn");
    assert_eq!(count(|e| matches!(e, SessionEvent::TurnEnded { ok: true })), 2);
    assert_eq!(state.usage, last);
    assert_eq!(state.turns, 2);
}

#[test]
fn t08_the_empty_result_of_a_resume_yields_nothing() {
    let (events, state) = replay("resumed-after-kill.jsonl");

    assert_eq!(events, vec![SessionEvent::Started { session: SESSION.to_owned() }]);
    assert_eq!(state.turns, 0);
}

#[test]
fn t09_not_logged_in_is_an_auth_failure() {
    let (events, state) = replay("not-logged-in.jsonl");

    assert!(events.iter().any(|e| matches!(e, SessionEvent::Error(SessionError::Auth(_)))));
    assert!(events.contains(&SessionEvent::TurnEnded { ok: false }));
    let end = ClaudeCode.end(&state, ExitInfo { code: Some(1), signal: None });
    assert!(matches!(end, SessionEnd::AuthFailed { .. }), "{end:?}");
}

#[test]
fn t10_a_reached_limit_names_its_reset_and_an_unnamed_error_is_an_api_error() {
    let exit = ExitInfo { code: Some(1), signal: None };
    let seconds =
        line_of("limit.jsonl", "rate_limit_event")["rate_limit_info"]["resetsAt"].as_i64().unwrap();

    let (events, state) = replay("limit.jsonl");
    assert!(events.contains(&SessionEvent::RateLimit {
        status: "rejected".to_owned(),
        reset_at: Some(seconds * 1000),
    }));
    let end = ClaudeCode.end(&state, exit);
    assert!(
        matches!(end, SessionEnd::UsageLimit { reset_at: Some(at), .. } if at == seconds * 1000),
        "{end:?}"
    );

    for name in ["api-error.jsonl", "limit-warning.jsonl"] {
        let (_, state) = replay(name);
        let end = ClaudeCode.end(&state, exit);
        assert!(matches!(end, SessionEnd::ApiError { .. }), "{name}: {end:?}");
    }
}

#[test]
fn t11_noise_yields_no_event_and_no_panic() {
    let mut state = ParseState::new();
    for line in [
        "",
        "not json",
        "[1,2]",
        "null",
        r#"{"type":"something_new","session_id":"x"}"#,
        r#"{"type":"user","message":{"content":[{"type":"tool_result"}]}}"#,
        r#"{"type":"rate_limit_event"}"#,
        r#"{"type":"system","subtype":"init"}"#,
        r#"{"type":"assistant"}"#,
    ] {
        assert_eq!(ClaudeCode.parse(line, &mut state), Vec::new(), "{line}");
    }
}

#[test]
fn every_tool_is_told_for_what_it_does() {
    let one = |line: Value| {
        let events = ClaudeCode.parse(&line.to_string(), &mut ParseState::new());
        let [SessionEvent::Step(step)] = events.as_slice() else { panic!("{events:?}") };
        step.clone()
    };
    let path = || "/work/a.rs".to_owned();
    for (tool, input, action) in [
        ("Read", json!({ "file_path": path() }), Action::Reads { path: path() }),
        ("Edit", json!({ "file_path": path() }), Action::Edits { path: path() }),
        ("Write", json!({ "file_path": path() }), Action::Edits { path: path() }),
        ("Grep", json!({ "pattern": "fn x" }), Action::Searches { pattern: "fn x".to_owned() }),
        (
            "WebFetch",
            json!({ "url": "https://a.b" }),
            Action::Browses { what: "https://a.b".into() },
        ),
        // A tool nobody knows, and one whose input is not what it was: told by the name.
        ("Later", json!({ "file_path": 3 }), Action::Uses { tool: "Later".to_owned() }),
        ("Read", json!({ "file_path": 3 }), Action::Uses { tool: "Read".to_owned() }),
    ] {
        let line = json!({ "type": "assistant", "message": { "content": [
            { "type": "tool_use", "id": "t", "name": tool, "input": input }
        ] } });
        assert_eq!(one(line), Step::Does { id: "t".to_owned(), action }, "{tool}");
    }
    // An answer in blocks, and a failure.
    let line = json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": "t", "is_error": true, "content": [
            { "type": "text", "text": "Exit code 1" }, { "type": "text", "text": "no" }
        ] }
    ] } });
    let output = "Exit code 1\nno".to_owned();
    assert_eq!(one(line), Step::Answers { id: "t".to_owned(), output, ok: false });
}

#[test]
fn t12_a_message_is_one_json_line() {
    let text = "a\"b\nc";
    let bytes = ClaudeCode.encode_message(text);

    assert_eq!(bytes.iter().filter(|b| **b == b'\n').count(), 1);
    assert_eq!(bytes.last(), Some(&b'\n'));
    let line: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(line["type"], "user");
    assert_eq!(line["message"]["content"], text);
}

#[test]
fn t13_login_runs_auth_login_in_the_state_folder() {
    let m = machine();
    let spec = ClaudeCode.login(&m.host).unwrap();

    assert_eq!(spec.program, m.program);
    assert_eq!(spec.args, ["auth", "login"]);
    assert_eq!(spec.env, vec![config_env(&m.host)]);
    assert!(spec.stdin.is_empty());
}

#[test]
fn t14_the_lead_gets_a_stop_hook_and_its_environment() {
    let m = machine();
    let mut lead = LeadContext {
        home: m.host.home.clone(),
        cwd: PathBuf::from("/work"),
        prompt: "You lead.".to_owned(),
        resume: None,
        env: vec![("WZDR_TOKEN".to_owned(), TOKEN.to_owned())],
        hook_command: "wzdr lead hook stop".to_owned(),
    };
    let spec = ClaudeCode.lead(&lead, &m.host).unwrap();

    let settings = m.host.home.join("lead/claude-settings.json");
    let [(path, text)] = spec.files.as_slice() else { panic!("{:?}", spec.files) };
    assert_eq!(path, &settings);
    let hooks: Value = serde_json::from_str(text).unwrap();
    assert_eq!(hooks["hooks"]["Stop"][0]["hooks"][0]["command"], "wzdr lead hook stop");
    assert_eq!(hooks["hooks"]["Stop"][0]["hooks"][0]["type"], "command");
    assert_eq!(
        spec.args,
        ["--settings", &settings.to_string_lossy(), "--append-system-prompt", "You lead."]
    );
    assert_eq!(spec.program, m.program);
    assert_eq!(spec.env, lead.env);
    assert!(!spec.resumed);

    lead.resume = Some(SESSION.to_owned());
    let spec = ClaudeCode.lead(&lead, &m.host).unwrap();
    assert_eq!(value_of(&spec.args, "--resume"), SESSION);
    assert!(spec.resumed);
}

#[test]
fn t15_each_role_gets_its_allow_list_and_never_an_agent_or_scheduling_tool() {
    let m = machine();
    let tools_of = |role: &str| {
        let args = launch(&run(role), &m.host).args;
        assert_eq!(value_of(&args, "--tools"), value_of(&args, "--allowedTools"), "{role}");
        value_of(&args, "--tools").split(',').map(str::to_owned).collect::<Vec<_>>()
    };
    let base = ["Bash", "Read", "Edit", "Write", "Glob", "Grep"];
    assert_eq!(tools_of("worker"), base);
    assert_eq!(tools_of("qc"), base);
    assert_eq!(tools_of("a-custom-role"), base);
    let researcher = tools_of("researcher");
    assert_eq!(researcher[..base.len()], base);
    assert_eq!(researcher[base.len()..], ["WebSearch", "WebFetch"]);

    for role in ["worker", "qc", "researcher"] {
        for tool in tools_of(role) {
            let banned = ["CronCreate", "RemoteTrigger", "Task", "Agent", "Workflow", "Skill"];
            assert!(!banned.contains(&tool.as_str()), "{role} is given {tool}");
        }
    }
}

fn run_settings() -> (Vec<String>, Value) {
    let m = machine();
    let args = launch(&run("worker"), &m.host).args;
    let settings = serde_json::from_str(value_of(&args, "--settings")).unwrap();
    (args, settings)
}

#[test]
fn t16_a_run_gets_no_skill_of_the_account() {
    let (args, settings) = run_settings();

    assert!(args.iter().any(|a| a == "--disable-slash-commands"));
    assert_eq!(settings["syncClaudeAiSkills"], false);
}

#[test]
fn t22_a_run_gets_no_shared_memory() {
    assert_eq!(run_settings().1["autoMemoryEnabled"], false);
}

#[test]
fn t23_a_run_adds_no_commit_trailer() {
    let (_, settings) = run_settings();

    assert_eq!(settings["includeCoAuthoredBy"], false);
    assert_eq!(settings["attribution"], json!({ "commit": "", "pr": "" }));
}

#[test]
fn t17_a_success_with_a_refused_permission_is_a_failed_turn_that_names_the_tools() {
    let (events, state) = replay("refused.jsonl");

    assert!(events.contains(&SessionEvent::TurnEnded { ok: false }));
    assert_eq!(ClaudeCode.end(&state, CLEAN_EXIT), blocked("Edit, Bash", NOBODY));
}

/// The stream of M14's `manual` control: a line for each refusal, then a
/// turn that ends `success` and lists them.
#[test]
fn t24_the_measured_refusal_blocks_the_session_with_its_words() {
    let (events, state) = replay("refused-m14.jsonl");

    assert!(events.contains(&SessionEvent::TurnEnded { ok: false }));
    assert_eq!(
        ClaudeCode.end(&state, CLEAN_EXIT),
        blocked(
            "Edit, Bash",
            "Claude requested permissions to write to <scratch>/m14/hello.txt, but you haven't \
             granted it yet."
        )
    );
}

#[test]
fn t25_the_providers_troubles_come_before_a_refusal_and_a_failed_turn_after_it() {
    let (_, mut state) = replay("refused.jsonl");
    state.last_error = Some(SessionError::Api("overloaded".to_owned()));
    assert_eq!(ClaudeCode.end(&state, CLEAN_EXIT), blocked("Edit, Bash", NOBODY));
    let killed = ExitInfo { code: None, signal: Some(9) };
    state.last_error = None;
    assert_eq!(ClaudeCode.end(&state, killed), blocked("Edit, Bash", NOBODY));

    state.last_error = Some(SessionError::Auth("no".to_owned()));
    let end = ClaudeCode.end(&state, CLEAN_EXIT);
    assert!(matches!(end, SessionEnd::AuthFailed { .. }), "{end:?}");
    state.last_error = Some(SessionError::Limit("spent".to_owned()));
    let end = ClaudeCode.end(&state, CLEAN_EXIT);
    assert!(matches!(end, SessionEnd::UsageLimit { .. }), "{end:?}");
}

#[test]
fn t18_a_later_clean_turn_does_not_undo_a_refusal() {
    let (events, state) = replay("refused-then-clean.jsonl");

    assert_eq!(events.last(), Some(&SessionEvent::TurnEnded { ok: true }));
    assert_eq!(ClaudeCode.end(&state, CLEAN_EXIT), blocked("Edit, Bash", NOBODY));
}

const NOBODY: &str = "nobody was there to grant the permission";

fn blocked(tool: &str, reason: &str) -> SessionEnd {
    SessionEnd::Blocked { tool: tool.to_owned(), reason: reason.to_owned() }
}

#[test]
fn t21_a_later_clean_turn_recovers_from_an_api_error() {
    let (events, state) = replay("error-then-clean.jsonl");

    assert!(events.contains(&SessionEvent::TurnEnded { ok: false }));
    assert_eq!(events.last(), Some(&SessionEvent::TurnEnded { ok: true }));
    assert_eq!(ClaudeCode.end(&state, CLEAN_EXIT), SessionEnd::Completed);
}

#[test]
fn t19_probe_says_what_is_missing() {
    // The program is run: it must sit where executing is allowed.
    let mut m = machine_in(TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap());
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("cat > \"$1\" && chmod 755 \"$1\"")
        .arg("_")
        .arg(&m.program)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"#!/bin/sh\necho \"2.1.341 (Claude Code)\"\n").unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "failed to write fake claude: {status}");

    let probe = ClaudeCode.probe(&m.host);
    assert!(!probe.available);
    assert_eq!(probe.version.as_deref(), Some("2.1.341"));
    assert_eq!(probe.detail, "run `wzdr harness login claude-code`");

    fs::write(m.host.home.join(STATE_DIR).join(".credentials.json"), "{}").unwrap();
    let probe = ClaudeCode.probe(&m.host);
    assert!(probe.available, "{}", probe.detail);

    // A token file counts in its own mode only.
    m.host.auth_mode = Some("token_file".to_owned());
    assert!(!ClaudeCode.probe(&m.host).available);
    fs::write(m.host.home.join(TOKEN_FILE), TOKEN).unwrap();
    assert!(ClaudeCode.probe(&m.host).available);

    // The configured program wins over the search path.
    m.host.program_override = Some("no-such-program".to_owned());
    let probe = ClaudeCode.probe(&m.host);
    assert!(!probe.available);
    assert_eq!(probe.version, None);
    assert!(matches!(
        ClaudeCode.launch(&run("worker"), &m.host),
        Err(HarnessError::NotInstalled(_))
    ));
    m.host.program_override = Some(m.program.to_string_lossy().into_owned());
    m.host.path = Vec::new();
    assert!(ClaudeCode.probe(&m.host).available);
}

#[test]
fn t20_launch_without_a_state_folder_is_not_logged_in() {
    let m = machine();
    fs::remove_dir_all(m.host.home.join(STATE_DIR)).unwrap();

    let refused = ClaudeCode.launch(&run("worker"), &m.host);
    assert!(matches!(refused, Err(HarnessError::NotLoggedIn(_))), "{refused:?}");
}

#[test]
fn c50_t01_rate_limit_emits_quota_windows() {
    let line = include_str!("fixtures/claude-rate-limit.jsonl").trim();
    let mut state = ParseState::new();
    let events = ClaudeCode.parse(line, &mut state);
    assert_eq!(
        events[0],
        SessionEvent::RateLimit { status: "allowed".into(), reset_at: Some(1_900_000_000_000) }
    );
    let quotas: Vec<&QuotaReading> = events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Quota(reading) => Some(reading),
            _ => None,
        })
        .collect();
    assert_eq!(quotas.len(), 2, "{quotas:?}");
    assert_eq!(
        quotas[0],
        &QuotaReading {
            name: "five_hour".into(),
            label: None,
            used: Some(0.04),
            reset_at: Some(1_900_000_000_000),
            status: Some("allowed".into()),
        }
    );
    assert_eq!(
        quotas[1],
        &QuotaReading {
            name: "seven_day".into(),
            label: None,
            used: Some(0.46),
            reset_at: Some(1_900_500_000_000),
            status: Some("allowed_warning".into()),
        }
    );

    // Without `unifiedWindows`: one reading named by `rateLimitType` with no share.
    let no_windows = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1900000000,"rateLimitType":"five_hour"}}"#;
    let events = ClaudeCode.parse(no_windows, &mut ParseState::new());
    assert_eq!(
        events,
        vec![
            SessionEvent::RateLimit { status: "allowed".into(), reset_at: Some(1_900_000_000_000) },
            SessionEvent::Quota(QuotaReading {
                name: "five_hour".into(),
                label: None,
                used: None,
                reset_at: Some(1_900_000_000_000),
                status: Some("allowed".into()),
            }),
        ]
    );

    // A member that is a string or lacks a numeric utilization is skipped without panicking.
    let bad_member = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1900000000,"unifiedWindows":{"bad":"not-an-object","no_num":{"utilization":"nan"},"ok":{"utilization":0.12,"resetsAt":1900000000,"status":"allowed"}}}}"#;
    let events = ClaudeCode.parse(bad_member, &mut ParseState::new());
    assert_eq!(
        events,
        vec![
            SessionEvent::RateLimit { status: "allowed".into(), reset_at: Some(1_900_000_000_000) },
            SessionEvent::Quota(QuotaReading {
                name: "ok".into(),
                label: None,
                used: Some(0.12),
                reset_at: Some(1_900_000_000_000),
                status: Some("allowed".into()),
            }),
        ]
    );
}

#[test]
fn c50_t02_result_subtracts_cost_before() {
    let result_line = r#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"total_cost_usd":0.0046,"usage":{"input_tokens":10,"output_tokens":5}}"#;

    let mut state = ParseState { cost_before: Some(0.0029), ..ParseState::new() };
    let events = ClaudeCode.parse(result_line, &mut state);
    let cost = match &events[0] {
        SessionEvent::Usage(u) => u.cost_usd.unwrap(),
        other => panic!("expected usage, got {other:?}"),
    };
    assert!((cost - 0.0017).abs() < 1e-12, "cost={cost}");

    // With `cost_before` none: the total.
    let mut state = ParseState::new();
    let events = ClaudeCode.parse(result_line, &mut state);
    assert!(matches!(&events[0], SessionEvent::Usage(u) if u.cost_usd == Some(0.0046)));

    // A total below `cost_before`: clamped at 0.
    let mut state = ParseState { cost_before: Some(0.01), ..ParseState::new() };
    let events = ClaudeCode.parse(result_line, &mut state);
    assert!(matches!(&events[0], SessionEvent::Usage(u) if u.cost_usd == Some(0.0)));
}
