#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use wzdr_core::model::{RunKind, Usage};
use wzdr_core::transcript::{Action, Step};
use wzdr_harness::claude::ClaudeCode;
use wzdr_harness::fake::{FAKE_EVENT_PREFIX, FakeHarness, FakeOneShot};
use wzdr_harness::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HarnessSet, HostEnv, LeadContext,
    ParseState, Probe, RoleSpec, RunContext, SessionEnd, SessionError, SessionEvent, Steer,
};
use wzdr_sandbox::SandboxNeeds;

fn sample_host() -> HostEnv {
    HostEnv {
        home: PathBuf::from("/tmp/wzdr-home"),
        self_exe: PathBuf::from("/usr/local/bin/wzdr"),
        path: vec![PathBuf::from("/usr/bin")],
        program_override: None,
        auth_mode: None,
    }
}

fn sample_run(resume: Option<&str>, sandboxed: bool) -> RunContext {
    RunContext {
        run: 42,
        card: 7,
        kind: RunKind::Work,
        role: RoleSpec {
            name: "worker".to_owned(),
            instance: 1,
            model: None,
            effort: None,
            prompt: "Be helpful.".to_owned(),
        },
        workdir: PathBuf::from("/tmp/repo/.worktrees/card-7"),
        run_dir: PathBuf::from("/tmp/wzdr-home/runs/42"),
        context_dir: PathBuf::from("/tmp/wzdr-home/runs/42/context"),
        first_message: "Implement the card.".to_owned(),
        resume: resume.map(str::to_owned),
        sandboxed,
        env: vec![
            ("WZDR_CARD".to_owned(), "7".to_owned()),
            ("WZDR_RUN".to_owned(), "42".to_owned()),
        ],
    }
}

#[test]
fn t01_parse_five_events_and_ignores_unprefixed() {
    let fake = FakeHarness;
    let mut state = ParseState::new();

    let started = format!(r#"{FAKE_EVENT_PREFIX}{{"event":"started","session":"sess-1"}}"#);
    assert_eq!(
        fake.parse(&started, &mut state),
        vec![SessionEvent::Started { session: "sess-1".to_owned() }]
    );
    assert_eq!(state.session.as_deref(), Some("sess-1"));

    // A second `started` event does not overwrite the first recorded session id.
    let second_started = format!(r#"{FAKE_EVENT_PREFIX}{{"event":"started","session":"sess-2"}}"#);
    assert_eq!(
        fake.parse(&second_started, &mut state),
        vec![SessionEvent::Started { session: "sess-2".to_owned() }]
    );
    assert_eq!(state.session.as_deref(), Some("sess-1"));

    let turn = format!(r#"{FAKE_EVENT_PREFIX}{{"event":"turn_ended","ok":true}}"#);
    assert_eq!(fake.parse(&turn, &mut state), vec![SessionEvent::TurnEnded { ok: true }]);
    assert_eq!(state.turns, 1);

    let usage_line = format!(
        r#"{FAKE_EVENT_PREFIX}{{"event":"usage","input_tokens":100,"output_tokens":25,"cache_read_tokens":10,"cache_write_tokens":5,"cost_usd":0.12}}"#
    );
    let expected_usage = Usage {
        input_tokens: 100,
        output_tokens: 25,
        cache_read_tokens: 10,
        cache_write_tokens: 5,
        cost_usd: Some(0.12),
    };
    assert_eq!(fake.parse(&usage_line, &mut state), vec![SessionEvent::Usage(expected_usage)]);

    let rate_limit = format!(
        r#"{FAKE_EVENT_PREFIX}{{"event":"rate_limit","status":"rejected","reset_at":999000}}"#
    );
    assert_eq!(
        fake.parse(&rate_limit, &mut state),
        vec![SessionEvent::RateLimit { status: "rejected".to_owned(), reset_at: Some(999_000) }]
    );
    assert_eq!(state.limit_reset_at, Some(999_000));

    // `allowed` rate-limit notices must not record a limit reset timestamp.
    let mut allowed_state = ParseState::new();
    let allowed_limit = format!(
        r#"{FAKE_EVENT_PREFIX}{{"event":"rate_limit","status":"allowed","reset_at":555000}}"#
    );
    assert_eq!(
        fake.parse(&allowed_limit, &mut allowed_state),
        vec![SessionEvent::RateLimit { status: "allowed".to_owned(), reset_at: Some(555_000) }]
    );
    assert_eq!(allowed_state.limit_reset_at, None);

    let error_line =
        format!(r#"{FAKE_EVENT_PREFIX}{{"event":"error","kind":"api","detail":"upstream 502"}}"#);
    assert_eq!(
        fake.parse(&error_line, &mut state),
        vec![SessionEvent::Error(SessionError::Api("upstream 502".to_owned()))]
    );

    let activity_line =
        format!(r#"{FAKE_EVENT_PREFIX}{{"event":"activity","summary":"edited src/lib.rs"}}"#);
    assert_eq!(
        fake.parse(&activity_line, &mut state),
        vec![
            SessionEvent::Step(Step::Does {
                id: String::new(),
                action: Action::Uses { tool: "edited src/lib.rs".to_owned() },
            }),
            SessionEvent::Step(Step::Answers {
                id: String::new(),
                output: String::new(),
                ok: true
            }),
        ]
    );
    let steps = [
        (
            r#"{"event":"says","text":"I look."}"#,
            Step::Says { text: "I look.".into(), more: false },
        ),
        (
            r#"{"event":"runs","id":"1","command":"cargo test"}"#,
            Step::Does { id: "1".into(), action: Action::runs("cargo test", None) },
        ),
        (
            r#"{"event":"edits","id":"2","path":"a.rs"}"#,
            Step::Does { id: "2".into(), action: Action::Edits { path: "a.rs".into() } },
        ),
        (
            r#"{"event":"answers","id":"1","output":"FAILED","ok":false}"#,
            Step::Answers { id: "1".into(), output: "FAILED".into(), ok: false },
        ),
    ];
    for (line, step) in steps {
        let events = fake.parse(&format!("{FAKE_EVENT_PREFIX}{line}"), &mut state);
        assert_eq!(events, vec![SessionEvent::Step(step)], "{line}");
    }

    // Lines without the prefix or invalid JSON produce no events and do not panic.
    assert!(fake.parse(r#"{"event":"started","session":"ignored"}"#, &mut state).is_empty());
    assert!(fake.parse("plain stdout text", &mut state).is_empty());
    assert!(fake.parse(&format!("{FAKE_EVENT_PREFIX}not-json"), &mut state).is_empty());
}

#[test]
fn t02_end_classifications() {
    let fake = FakeHarness;

    // turn_ended + exit 0 -> Completed
    let mut completed = ParseState::new();
    fake.parse(
        &format!(r#"{FAKE_EVENT_PREFIX}{{"event":"turn_ended","ok":true}}"#),
        &mut completed,
    );
    assert_eq!(
        fake.end(&completed, ExitInfo { code: Some(0), signal: None }),
        SessionEnd::Completed
    );

    // Auth error -> AuthFailed
    let mut auth = ParseState::new();
    fake.parse(
        &format!(r#"{FAKE_EVENT_PREFIX}{{"event":"error","kind":"auth","detail":"bad token"}}"#),
        &mut auth,
    );
    assert_eq!(
        fake.end(&auth, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::AuthFailed { detail: "bad token".to_owned() }
    );

    // Limit error with reset_at -> UsageLimit { reset_at, detail }
    let mut limit = ParseState::new();
    fake.parse(
        &format!(
            r#"{FAKE_EVENT_PREFIX}{{"event":"rate_limit","status":"rejected","reset_at":1234567}}"#
        ),
        &mut limit,
    );
    fake.parse(
        &format!(r#"{FAKE_EVENT_PREFIX}{{"event":"error","kind":"limit","detail":"quota hit"}}"#),
        &mut limit,
    );
    assert_eq!(
        fake.end(&limit, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::UsageLimit { reset_at: Some(1_234_567), detail: "quota hit".to_owned() }
    );

    // Limit error carrying reset_at directly -> UsageLimit with that reset_at
    let mut limit_inline = ParseState::new();
    fake.parse(
        &format!(
            r#"{FAKE_EVENT_PREFIX}{{"event":"error","kind":"limit","detail":"slow down","reset_at":7654321}}"#
        ),
        &mut limit_inline,
    );
    assert_eq!(
        fake.end(&limit_inline, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::UsageLimit { reset_at: Some(7_654_321), detail: "slow down".to_owned() }
    );

    // API error -> ApiError
    let mut api = ParseState::new();
    fake.parse(
        &format!(r#"{FAKE_EVENT_PREFIX}{{"event":"error","kind":"api","detail":"rate 500"}}"#),
        &mut api,
    );
    assert_eq!(
        fake.end(&api, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::ApiError { detail: "rate 500".to_owned() }
    );

    // A refused tool -> Blocked, even through a later turn, and before an API error.
    let mut refused = ParseState::new();
    let mut said = |event: &str| fake.parse(&format!("{FAKE_EVENT_PREFIX}{event}"), &mut refused);
    said(r#"{"event":"blocked","tool":"Bash","reason":"not granted"}"#);
    let turn = said(r#"{"event":"turn_ended"}"#);
    assert_eq!(turn, vec![SessionEvent::TurnEnded { ok: false }]);
    said(r#"{"event":"turn_ended"}"#);
    said(r#"{"event":"error","kind":"api","detail":"rate 500"}"#);
    let blocked = SessionEnd::Blocked { tool: "Bash".to_owned(), reason: "not granted".to_owned() };
    assert_eq!(fake.end(&refused, ExitInfo { code: Some(0), signal: None }), blocked);

    // Exit by signal with nothing parsed -> Crashed
    let empty = ParseState::new();
    assert!(matches!(
        fake.end(&empty, ExitInfo { code: None, signal: Some(9) }),
        SessionEnd::Crashed { .. }
    ));

    // Exit 0 with nothing parsed -> Crashed (no completed turn)
    assert!(matches!(
        fake.end(&empty, ExitInfo { code: Some(0), signal: None }),
        SessionEnd::Crashed { .. }
    ));

    // Non-zero exit after a clean turn with no error -> Crashed
    assert!(matches!(
        fake.end(&completed, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::Crashed { .. }
    ));

    // `turn_ended { ok: false }` + exit 0 with no error event -> ApiError
    let mut failed_turn = ParseState::new();
    fake.parse(
        &format!(r#"{FAKE_EVENT_PREFIX}{{"event":"turn_ended","ok":false}}"#),
        &mut failed_turn,
    );
    assert!(matches!(
        fake.end(&failed_turn, ExitInfo { code: Some(0), signal: None }),
        SessionEnd::ApiError { .. }
    ));
}

#[test]
fn t03_usage_events_replace_cumulative() {
    let fake = FakeHarness;
    let mut state = ParseState::new();

    let first = format!(
        r#"{FAKE_EVENT_PREFIX}{{"event":"usage","input_tokens":10,"output_tokens":5,"cost_usd":0.01}}"#
    );
    let second = format!(
        r#"{FAKE_EVENT_PREFIX}{{"event":"usage","input_tokens":42,"output_tokens":18,"cache_read_tokens":7,"cost_usd":0.05}}"#
    );

    fake.parse(&first, &mut state);
    assert_eq!(state.usage.input_tokens, 10);
    assert_eq!(state.usage.output_tokens, 5);

    fake.parse(&second, &mut state);
    assert_eq!(
        state.usage,
        Usage {
            input_tokens: 42,
            output_tokens: 18,
            cache_read_tokens: 7,
            cache_write_tokens: 0,
            cost_usd: Some(0.05),
        }
    );
}

#[test]
fn t04_launch_resume_argument() {
    let fake = FakeHarness;
    let host = sample_host();

    let fresh = fake.launch(&sample_run(None, false), &host).unwrap();
    assert_eq!(fresh.program, host.self_exe);
    assert_eq!(fresh.args, vec!["fake-agent".to_owned()]);
    assert_eq!(
        fresh.env,
        vec![("WZDR_CARD".to_owned(), "7".to_owned()), ("WZDR_RUN".to_owned(), "42".to_owned()),]
    );

    let resumed = fake.launch(&sample_run(Some("s1"), false), &host).unwrap();
    assert_eq!(resumed.args, vec!["fake-agent".to_owned(), "--resume".to_owned(), "s1".to_owned()]);

    // Inside the sandbox `wzdr-engine` mounts `self_exe` at `/opt/wzdr/bin/wzdr`.
    let sandboxed = fake.launch(&sample_run(Some("s1"), true), &host).unwrap();
    assert_eq!(sandboxed.program, PathBuf::from("/opt/wzdr/bin/wzdr"));
    assert_eq!(
        sandboxed.args,
        vec!["fake-agent".to_owned(), "--resume".to_owned(), "s1".to_owned()]
    );
}

#[test]
fn t05_harness_set_standard_and_with() {
    let with_fake = HarnessSet::standard(true);
    assert_eq!(with_fake.ids(), vec!["claude-code", "hermes", "agy", "fake", "fake-oneshot"]);
    assert!(with_fake.get("claude-code").is_some());
    assert!(with_fake.get("fake").is_some());
    assert!(with_fake.get("unknown").is_none());

    let without_fake = HarnessSet::standard(false);
    assert_eq!(without_fake.ids(), vec!["claude-code", "hermes", "agy"]);
    assert!(without_fake.get("fake").is_none());

    let host = sample_host();
    let claude_probe = without_fake.get("claude-code").unwrap().probe(&host);
    assert!(!claude_probe.available);
    assert!(claude_probe.detail.contains("claude"));

    struct CustomStub(&'static str);
    impl Harness for CustomStub {
        fn id(&self) -> &'static str {
            self.0
        }
        fn probe(&self, _host: &HostEnv) -> Probe {
            Probe { available: true, version: None, reason: None, detail: "custom".to_owned() }
        }
        fn capabilities(&self) -> Capabilities {
            Capabilities { steer: Steer::None, resume: false, usage: false, needs_network: false }
        }
        fn sandbox_needs(&self, _host: &HostEnv) -> SandboxNeeds {
            SandboxNeeds { mounts: Vec::new(), env: Vec::new(), network: false }
        }
        fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
            Ok(())
        }
        fn launch(&self, _run: &RunContext, _host: &HostEnv) -> Result<CommandSpec, HarnessError> {
            Err(HarnessError::Unsupported("stub".to_owned()))
        }
        fn encode_message(&self, _text: &str) -> Vec<u8> {
            Vec::new()
        }
        fn parse(&self, _line: &str, _state: &mut ParseState) -> Vec<SessionEvent> {
            Vec::new()
        }
        fn end(&self, _state: &ParseState, _exit: ExitInfo) -> SessionEnd {
            SessionEnd::Completed
        }
        fn lead(
            &self,
            _lead: &LeadContext,
            _host: &HostEnv,
        ) -> Result<wzdr_harness::LeadSpec, HarnessError> {
            Err(HarnessError::Unsupported("stub".to_owned()))
        }
        fn login(&self, _host: &HostEnv) -> Option<CommandSpec> {
            None
        }
    }

    // `with` adds a new id and replaces an existing id in place.
    let replaced = with_fake.with(Box::new(CustomStub("extra"))).with(Box::new(CustomStub("fake")));
    assert_eq!(
        replaced.ids(),
        vec!["claude-code", "hermes", "agy", "fake", "fake-oneshot", "extra"]
    );
    assert_eq!(replaced.get("fake").unwrap().probe(&host).detail, "custom");
}

#[test]
fn t06_harness_trait_object_safe_and_send_sync() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}

    assert_send_sync::<dyn Harness>();
    assert_send_sync::<FakeHarness>();
    assert_send_sync::<ClaudeCode>();
    assert_send_sync::<HarnessSet>();

    let boxed: Box<dyn Harness> = Box::new(FakeHarness);
    assert_eq!(boxed.id(), "fake");

    // Verify encode_message, capabilities, sandbox_needs, inject, lead, login through dyn Harness.
    let caps = boxed.capabilities();
    assert_eq!(caps.steer, Steer::Stdin);
    assert!(caps.resume);
    assert!(caps.usage);
    assert!(!caps.needs_network);

    let host = sample_host();
    assert!(boxed.probe(&host).available);
    assert!(!boxed.sandbox_needs(&host).network);
    assert!(boxed.inject(&sample_run(None, false)).is_ok());
    assert!(boxed.login(&host).is_none());

    let encoded = boxed.encode_message("line 1\nline 2");
    let as_str = std::str::from_utf8(&encoded).unwrap();
    assert!(as_str.ends_with('\n'));
    assert_eq!(as_str.matches('\n').count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(as_str.trim_end()).unwrap();
    assert_eq!(parsed["text"], "line 1\nline 2");

    let lead_spec = boxed
        .lead(
            &LeadContext {
                home: host.home.clone(),
                cwd: PathBuf::from("/tmp/repo"),
                prompt: "Lead prompt".to_owned(),
                resume: Some("lead-1".to_owned()),
                env: vec![("WZDR_TOKEN".to_owned(), "tok".to_owned())],
                hook_command: "wzdr lead hook stop".to_owned(),
            },
            &host,
        )
        .unwrap();
    assert_eq!(lead_spec.program, PathBuf::from("sh"));
    assert!(lead_spec.resumed);
    assert_eq!(lead_spec.env, vec![("WZDR_TOKEN".to_owned(), "tok".to_owned())]);
}

/// The second fake harness takes its messages from the inbox (plan §10.1, test 4 of C30; Hermes and
/// Antigravity have since been filled by their own cards).
#[test]
fn c30_t04_the_oneshot_is_told_by_a_file() {
    let host = sample_host();
    let set = HarnessSet::standard(true);
    let oneshot = set.get("fake-oneshot").unwrap();
    assert_eq!(oneshot.capabilities().steer, Steer::InboxFile);
    assert!(oneshot.capabilities().resume);
    let spec = oneshot.launch(&sample_run(None, false), &host).unwrap();
    assert!(spec.args.iter().any(|arg| arg == "--oneshot"), "{:?}", spec.args);
    assert_eq!(spec.args[0], "fake-agent");
    // The first fake harness names no such flag.
    let first = set.get("fake").unwrap().launch(&sample_run(None, false), &host).unwrap();
    assert!(!first.args.iter().any(|arg| arg == "--oneshot"));
    // Its events are the first one's.
    let mut state = ParseState::new();
    let line = r#"wzdr-fake {"event":"turn_ended"}"#;
    assert_eq!(oneshot.parse(line, &mut state), vec![SessionEvent::TurnEnded { ok: true }]);
}

#[test]
fn c50_t05_fake_parses_quota_event() {
    let mut state = ParseState::new();
    let line = r#"wzdr-fake {"event":"quota","name":"five_hour","used":0.42,"status":"allowed"}"#;
    let expected = vec![SessionEvent::Quota(wzdr_core::ops::QuotaReading {
        name: "five_hour".into(),
        label: None,
        used: Some(0.42),
        reset_at: None,
        status: Some("allowed".into()),
    })];
    assert_eq!(FakeHarness.parse(line, &mut state), expected);
    assert_eq!(FakeOneShot.parse(line, &mut state), expected);
}
