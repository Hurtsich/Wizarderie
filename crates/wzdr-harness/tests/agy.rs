#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The Antigravity (`agy`) adapter (plan §10.4, the tests of C33).

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use wzdr_core::model::{RunKind, Usage};
use wzdr_core::ops::QuotaReading;
use wzdr_core::transcript::{Action, Step};
use wzdr_harness::agy::{ARG_MAX, Agy, GUEST_PROGRAM, MIN_VERSION, STATE_DIR, parse_quota};
use wzdr_harness::steer::INBOX_VAR;
use wzdr_harness::{
    ExitInfo, Harness, HostEnv, LeadContext, ParseState, RoleSpec, RunContext, SessionEnd,
    SessionError, SessionEvent, Steer,
};
use wzdr_sandbox::{Access, Backend, Mount, SandboxNeeds, SandboxSpec, system_mounts, wrap};

const CONVERSATION_ID: &str = "00000000-0000-4000-8000-000000000001";
const ADAPTER_SENTENCE: &str = "Before you end your turn, stop every command you started that does \
    not end by itself — a server, a watcher: this session does not end while one of them runs.";

struct Rig {
    dir: tempfile::TempDir,
    host: HostEnv,
}

impl Rig {
    fn new() -> Rig {
        Rig::with_agy(MIN_VERSION, 0)
    }

    fn with_agy(version: &str, login_status_exit: i32) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let log = dir.path().join("agy-invocations.log");
        script(
            &bin.join("agy"),
            &format!(
                "echo \"ARGS:$*|HOME:$HOME|FILE:$AGY_CLI_FORCE_FILE_TOKEN_STORAGE|UPD:$AGY_CLI_DISABLE_AUTO_UPDATE\" >> \"{log}\"\n\
                 case \"$1\" in\n\
                 --version) echo \"agy {version}\";;\n\
                 login) exit {login_status_exit};;\n\
                 esac\n",
                log = log.display()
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
        Rig { dir, host }
    }

    fn tool_home(&self) -> PathBuf {
        self.host.home.join(STATE_DIR)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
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
                model: Some("gemini-4-hydrogen-low".to_owned()),
                effort: Some("low".to_owned()),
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

    fn touch_conversation(&self, id: &str) {
        let path =
            self.tool_home().join(".gemini/antigravity-cli/conversations").join(format!("{id}.db"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }
}

fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let full = format!("#!/bin/sh\n{body}");
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("cat > \"$1\" && chmod 755 \"$1\"")
        .arg("_")
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(full.as_bytes()).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "failed to write script {}: {status}", path.display());
}

fn env_of(needs: &SandboxNeeds, name: &str) -> Option<String> {
    needs.env.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone())
}

fn mount_of<'a>(needs: &'a SandboxNeeds, guest: &Path) -> Option<&'a Mount> {
    needs.mounts.iter().find(|mount| mount.guest == guest)
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/agy").join(name);
    fs::read_to_string(path).unwrap()
}

fn feed(lines: &str, state: &mut ParseState) -> Vec<SessionEvent> {
    lines.lines().flat_map(|line| Agy.parse(line, state)).collect()
}

#[test]
fn t01_probe() {
    let absent = Rig::new();
    let mut no_path = absent.host.clone();
    no_path.path = vec![absent.path("empty")];
    assert!(!Agy.probe(&no_path).available);

    let old = Rig::with_agy("1.5.27", 0);
    let p_old = Agy.probe(&old.host);
    assert!(!p_old.available);
    assert!(p_old.detail.contains("needs 1.5.28"), "{}", p_old.detail);

    let signed_out = Rig::with_agy(MIN_VERSION, 1);
    let p_out = Agy.probe(&signed_out.host);
    assert!(!p_out.available);
    assert!(p_out.detail.contains("run `wzdr harness login agy`"), "{}", p_out.detail);
    assert!(p_out.detail.contains("network"), "{}", p_out.detail);

    let ok = Rig::with_agy(MIN_VERSION, 0);
    let p_ok = Agy.probe(&ok.host);
    assert!(p_ok.available, "{}", p_ok.detail);
    assert_eq!(p_ok.version.as_deref(), Some(MIN_VERSION));

    let log = fs::read_to_string(ok.path("agy-invocations.log")).unwrap();
    let status_line = log.lines().find(|l| l.starts_with("ARGS:login --status|")).unwrap();
    assert!(status_line.contains(&format!("HOME:{}", ok.tool_home().display())), "{status_line}");
    assert!(status_line.contains("FILE:1|"), "{status_line}");
    assert!(status_line.contains("UPD:true"), "{status_line}");
}

#[test]
fn t02_run_needs() {
    let rig = Rig::new();
    fs::create_dir_all(rig.tool_home().join(".gemini")).unwrap();
    let run = rig.run(None, true);

    let needs = Agy.run_needs(&run, &rig.host).unwrap();
    assert!(needs.network);

    let prog = mount_of(&needs, Path::new(GUEST_PROGRAM)).unwrap();
    assert_eq!(prog.access, Access::ReadOnly);

    for sub in [".gemini", ".config/antigravity", ".cache/antigravity"] {
        assert!(rig.tool_home().join(sub).is_dir(), "{sub}");
        let m = mount_of(&needs, &Path::new("/home/agent").join(sub)).unwrap();
        assert_eq!(m.host, rig.tool_home().join(sub));
        assert_eq!(m.access, Access::ReadWrite);
    }

    let harness_dir = run.run_dir.join("harness");
    let h_mount = mount_of(&needs, &harness_dir).unwrap();
    assert_eq!(h_mount.access, Access::ReadOnly);

    assert_eq!(env_of(&needs, "AGY_CLI_FORCE_FILE_TOKEN_STORAGE").as_deref(), Some("1"));
    assert_eq!(env_of(&needs, "AGY_CLI_DISABLE_AUTO_UPDATE").as_deref(), Some("true"));
    let bash_env = harness_dir.join("bash-env");
    assert_eq!(env_of(&needs, "BASH_ENV").as_deref(), Some(bash_env.to_string_lossy().as_ref()));

    // Neither steer mount nor WZDR_INBOX.
    assert!(mount_of(&needs, &run.run_dir.join("steer")).is_none());
    assert_eq!(env_of(&needs, INBOX_VAR), None);

    // Passes the sandbox's own check when the engine's two are added.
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

    // Plug-in files and bash-env.
    let plugin_dir = harness_dir.join(".agents/plugins/wzdr-steer");
    let plugin: Value =
        serde_json::from_str(&fs::read_to_string(plugin_dir.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(plugin, json!({"name": "wzdr-steer", "version": "1.0.0"}));
    let hooks: Value =
        serde_json::from_str(&fs::read_to_string(plugin_dir.join("hooks.json")).unwrap()).unwrap();
    assert_eq!(
        hooks,
        json!({
            "wzdr-steer": {
                "PreInvocation": [{
                    "type": "command",
                    "command": "wzdr hook steer --format agy",
                    "timeout": 5
                }]
            }
        })
    );
    assert_eq!(
        fs::read_to_string(&bash_env).unwrap(),
        "# A command of the session has no terminal to read: its input is empty.\n\
         if [ -t 0 ]; then exec < /dev/null; fi\n\
         unset BASH_ENV\n"
    );

    // Without a sandbox: BASH_ENV and update switch, no login switch.
    let bare = Agy.run_needs(&rig.run(None, false), &rig.host).unwrap();
    assert_eq!(env_of(&bare, "AGY_CLI_FORCE_FILE_TOKEN_STORAGE"), None);
    assert_eq!(env_of(&bare, "AGY_CLI_DISABLE_AUTO_UPDATE").as_deref(), Some("true"));
    assert_eq!(env_of(&bare, "BASH_ENV").as_deref(), Some(bash_env.to_string_lossy().as_ref()));
}

#[test]
fn t03_launch() {
    let rig = Rig::new();
    let run = rig.run(None, true);
    let spec = Agy.launch(&run, &rig.host).unwrap();
    assert_eq!(spec.program, PathBuf::from(GUEST_PROGRAM));
    assert!(spec.stdin.is_empty());
    assert!(
        spec.args
            .windows(2)
            .any(|w| w
                == ["-p", &format!("Be helpful.\n\n{ADAPTER_SENTENCE}\n\nImplement the card.")])
    );
    assert!(spec.args.windows(2).any(|w| w == ["--output-format", "stream-json"]));
    assert!(spec.args.iter().any(|a| a == "--disable-slash-commands"));
    assert!(
        spec.args
            .windows(2)
            .any(|w| w == ["--add-dir", &run.run_dir.join("harness").display().to_string()])
    );
    assert!(spec.args.iter().any(|a| a == "--dangerously-skip-permissions"));
    assert!(spec.args.windows(2).any(|w| w == ["--model", "gemini-4-hydrogen-low"]));
    assert!(spec.args.windows(2).any(|w| w == ["--effort", "low"]));
    assert!(!spec.args.iter().any(|a| a == "--print-timeout"));

    // Outside the sandbox: program found, no --dangerously-skip-permissions.
    let bare = Agy.launch(&rig.run(None, false), &rig.host).unwrap();
    assert_eq!(bare.program, rig.path("bin/agy"));
    assert!(!bare.args.iter().any(|a| a == "--dangerously-skip-permissions"));

    // Resumed when state holds conversation: --conversation <id>.
    rig.touch_conversation(CONVERSATION_ID);
    let resumed = Agy.launch(&rig.run(Some(CONVERSATION_ID), true), &rig.host).unwrap();
    assert!(resumed.args.windows(2).any(|w| w == ["--conversation", CONVERSATION_ID]));
}

#[test]
fn t04_prompt_text_and_arg_max() {
    let rig = Rig::new();
    rig.touch_conversation(CONVERSATION_ID);
    let expected_prefix = format!("Be helpful.\n\n{ADAPTER_SENTENCE}\n\n");

    // Resumed process keeps role prompt + adapter sentence + message.
    let resumed = rig.run(Some(CONVERSATION_ID), true);
    let spec_r = Agy.launch(&resumed, &rig.host).unwrap();
    let p_r = &spec_r.args[spec_r.args.iter().position(|a| a == "-p").unwrap() + 1];
    assert_eq!(p_r, &format!("{expected_prefix}Implement the card."));

    // At ARG_MAX bytes: passed directly as -p argument.
    let mut exact = rig.run(None, true);
    exact.first_message = "x".repeat(ARG_MAX - expected_prefix.len());
    let whole_exact = format!("{expected_prefix}{}", exact.first_message);
    assert_eq!(whole_exact.len(), ARG_MAX);
    let spec_exact = Agy.launch(&exact, &rig.host).unwrap();
    let p_exact = &spec_exact.args[spec_exact.args.iter().position(|a| a == "-p").unwrap() + 1];
    assert_eq!(p_exact, &whole_exact);

    // One byte more: argument names prompt.md, which holds the whole.
    let mut over = rig.run(None, true);
    over.first_message = "x".repeat(ARG_MAX - expected_prefix.len() + 1);
    Agy.run_needs(&over, &rig.host).unwrap();
    let spec_over = Agy.launch(&over, &rig.host).unwrap();
    let p_over = &spec_over.args[spec_over.args.iter().position(|a| a == "-p").unwrap() + 1];
    let prompt_path = over.run_dir.join("harness/prompt.md");
    assert!(p_over.starts_with(&expected_prefix), "{p_over}");
    assert!(p_over.contains(&prompt_path.display().to_string()), "{p_over}");
    assert_eq!(
        fs::read_to_string(&prompt_path).unwrap(),
        format!("{expected_prefix}{}", over.first_message)
    );
}

#[test]
fn t05_parse_ok() {
    let mut state = ParseState::new();
    let events = feed(&fixture("ok.jsonl"), &mut state);
    assert_eq!(state.session.as_deref(), Some(CONVERSATION_ID));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, SessionEvent::Started { session } if session == CONVERSATION_ID))
    );
    let steps: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Step(step) => Some(step.clone()),
            _ => None,
        })
        .collect();
    // The words of the result line were already said.
    assert_eq!(
        steps,
        [
            Step::Does { id: "2".into(), action: Action::runs("make check", None) },
            Step::Answers { id: "2".into(), output: "check: OK\r\n".into(), ok: true },
            Step::Says { text: "Do".into(), more: false },
            Step::Says { text: "ne.\n".into(), more: true },
        ]
    );
    let usages: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Usage(u) => Some(u.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(usages.len(), 2);
    assert_eq!(
        usages[1],
        Usage {
            input_tokens: 12_300,
            output_tokens: 170,
            cache_read_tokens: 8_200,
            cache_write_tokens: 0,
            cost_usd: None,
        }
    );
    assert!(events.iter().any(|e| matches!(e, SessionEvent::TurnEnded { ok: true })));
    assert_eq!(Agy.end(&state, ExitInfo { code: Some(0), signal: None }), SessionEnd::Completed);
}

#[test]
fn t06_parse_signed_out() {
    let mut state = ParseState::new();
    let events = feed(&fixture("signed-out.jsonl"), &mut state);
    assert!(!events.iter().any(|e| matches!(e, SessionEvent::Started { .. })));
    assert!(matches!(
        Agy.end(&state, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::AuthFailed { .. }
    ));
}

#[test]
fn t07_parse_limit() {
    let mut state = ParseState { now: 1_000_000, ..ParseState::new() };
    feed(&fixture("limit.jsonl"), &mut state);
    assert_eq!(
        Agy.end(&state, ExitInfo { code: Some(3), signal: None }),
        SessionEnd::UsageLimit {
            reset_at: Some(1_000_000 + (38 * 60 + 3) * 1000),
            detail: "Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 38m3s.".to_owned(),
        }
    );

    // Without a duration: UsageLimit, no reset.
    let mut no_dur = ParseState { now: 1_000_000, ..ParseState::new() };
    Agy.parse(
        r#"{"event":"result","result":{"status":"ERROR","error":"Individual quota reached."}}"#,
        &mut no_dur,
    );
    assert!(matches!(
        Agy.end(&no_dur, ExitInfo { code: Some(3), signal: None }),
        SessionEnd::UsageLimit { reset_at: None, .. }
    ));

    // Lower case error: UsageLimit still.
    let mut lower = ParseState { now: 500, ..ParseState::new() };
    Agy.parse(
        r#"{"event":"result","result":{"status":"ERROR","error":"individual quota reached. resets in 1h2s"}}"#,
        &mut lower,
    );
    assert!(matches!(
        Agy.end(&lower, ExitInfo { code: Some(3), signal: None }),
        SessionEnd::UsageLimit { reset_at: Some(3_602_500), .. }
    ));
}

#[test]
fn t08_parse_error_and_interrupted() {
    let mut state = ParseState::new();
    feed(&fixture("error.jsonl"), &mut state);
    assert_eq!(
        Agy.end(&state, ExitInfo { code: Some(3), signal: None }),
        SessionEnd::ApiError {
            detail: "failed to construct executor: plan model not specified; you must specify a valid model".to_owned(),
        }
    );

    // Multi-line error: first line only.
    let mut multi = ParseState::new();
    Agy.parse(
        r#"{"event":"result","result":{"status":"ERROR","error":"invalid model selection\nAvailable models:\n  a\n  b"}}"#,
        &mut multi,
    );
    assert_eq!(
        Agy.end(&multi, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::ApiError { detail: "invalid model selection".to_owned() }
    );

    // Interrupted: no error.
    let mut interrupted = ParseState::new();
    let ev = Agy.parse(
        r#"{"event":"result","result":{"status":"ERROR","error":"interrupted","finished_reason":"interrupted"}}"#,
        &mut interrupted,
    );
    assert!(!ev.iter().any(|e| matches!(e, SessionEvent::Error(_))));
    assert!(interrupted.last_error.is_none());
}

#[test]
fn t09_parse_malformed_lines() {
    let mut state = ParseState::new();
    assert!(Agy.parse("not json", &mut state).is_empty());
    assert!(Agy.parse(r#"{"event":"init"}{"event":"result"}"#, &mut state).is_empty());
    assert!(Agy.parse("", &mut state).is_empty());
}

#[test]
fn t10_parse_resumed() {
    let mut state = ParseState::new();
    let events = feed(&fixture("resumed.jsonl"), &mut state);
    assert_eq!(state.session.as_deref(), Some(CONVERSATION_ID));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, SessionEvent::Started { session } if session == CONVERSATION_ID))
    );
    assert_eq!(
        state.usage,
        Usage {
            input_tokens: 11_000,
            output_tokens: 20,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cost_usd: None,
        }
    );
}

#[test]
fn t11_lead() {
    let rig = Rig::new();
    let lead = LeadContext {
        home: rig.host.home.clone(),
        cwd: rig.path("repo"),
        prompt: "Watch the board.".to_owned(),
        resume: Some(CONVERSATION_ID.to_owned()),
        env: vec![("WZDR_URL".to_owned(), "http://127.0.0.1:7717".to_owned())],
        hook_command: "wzdr lead hook stop".to_owned(),
    };
    let spec = Agy.lead(&lead, &rig.host).unwrap();
    let lead_dir = rig.host.home.join("lead/agy");
    assert!(spec.args.windows(2).any(|w| w == ["-i", "Watch the board."]));
    assert!(spec.args.windows(2).any(|w| w == ["--conversation", CONVERSATION_ID]));
    assert!(spec.args.windows(2).any(|w| w == ["--add-dir", &lead_dir.display().to_string()]));
    assert!(spec.resumed);
    assert_eq!(spec.env, lead.env);

    let plugin_dir = lead_dir.join(".agents/plugins/wzdr-lead");
    let (_, plugin_str) =
        spec.files.iter().find(|(p, _)| p == &plugin_dir.join("plugin.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(plugin_str).unwrap(),
        json!({"name": "wzdr-lead", "version": "1.0.0"})
    );
    let (_, hooks_str) =
        spec.files.iter().find(|(p, _)| p == &plugin_dir.join("hooks.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(hooks_str).unwrap(),
        json!({
            "wzdr-lead": {
                "Stop": [{
                    "type": "command",
                    "command": "wzdr lead hook stop --format agy",
                    "timeout": 5
                }]
            }
        })
    );
}

#[test]
fn t12_login() {
    let rig = Rig::new();
    assert!(!rig.tool_home().exists());
    let spec = Agy.login(&rig.host).unwrap();
    assert!(rig.tool_home().is_dir());
    assert_eq!(spec.args, vec!["login", "--no-browser"]);
    assert!(spec.env.contains(&("HOME".to_owned(), rig.tool_home().display().to_string())));
    assert!(spec.env.contains(&("AGY_CLI_FORCE_FILE_TOKEN_STORAGE".to_owned(), "1".to_owned())));
    assert!(spec.env.contains(&("AGY_CLI_DISABLE_AUTO_UPDATE".to_owned(), "true".to_owned())));
}

#[test]
fn t13_capabilities() {
    let caps = Agy.capabilities();
    assert_eq!(
        (caps.steer, caps.resume, caps.usage, caps.needs_network),
        (Steer::InboxFile, true, true, true)
    );
    assert!(Agy.encode_message("hello").is_empty());
}

#[test]
fn t14_parse_refused() {
    let mut state = ParseState::new();
    let events = feed(&fixture("refused.jsonl"), &mut state);
    assert!(
        events.iter().any(|e| matches!(
            e,
            SessionEvent::Step(Step::Does { action: Action::Edits { .. }, .. })
        ))
    );
    assert!(events.iter().any(|e| matches!(e, SessionEvent::TurnEnded { ok: false })));
    assert!(matches!(
        Agy.end(&state, ExitInfo { code: Some(0), signal: None }),
        SessionEnd::Blocked { ref tool, .. } if tool == "write_file"
    ));

    // Three entries, two with the same action -> two names, once each, joined by ", ".
    let mut multi = ParseState::new();
    Agy.parse(
        r#"{"event":"result","result":{"status":"SUCCESS","denied_actions":[{"action":"write_file"},{"action":"run_command"},{"action":"write_file"}]}}"#,
        &mut multi,
    );
    assert!(matches!(
        Agy.end(&multi, ExitInfo { code: Some(0), signal: None }),
        SessionEnd::Blocked { ref tool, .. } if tool == "write_file, run_command"
    ));
}

#[test]
fn t15_gone_conversation() {
    let rig = Rig::new();

    // Sandboxed, conversation missing: no --conversation, text names context_dir/prompt.md.
    let run_missing = rig.run(Some(CONVERSATION_ID), true);
    let spec_missing = Agy.launch(&run_missing, &rig.host).unwrap();
    assert!(!spec_missing.args.iter().any(|a| a == "--conversation"));
    let p_missing =
        &spec_missing.args[spec_missing.args.iter().position(|a| a == "-p").unwrap() + 1];
    let ctx_prompt = run_missing.context_dir.join("prompt.md").display().to_string();
    assert!(p_missing.contains(&ctx_prompt), "{p_missing}");
    assert!(p_missing.find(&ctx_prompt).unwrap() < p_missing.find("Implement the card.").unwrap());

    // Sandboxed, conversation present: --conversation <id>, no context prompt sentence.
    rig.touch_conversation(CONVERSATION_ID);
    let spec_present = Agy.launch(&rig.run(Some(CONVERSATION_ID), true), &rig.host).unwrap();
    assert!(spec_present.args.windows(2).any(|w| w == ["--conversation", CONVERSATION_ID]));
    let p_present =
        &spec_present.args[spec_present.args.iter().position(|a| a == "-p").unwrap() + 1];
    assert!(!p_present.contains(&ctx_prompt), "{p_present}");

    // Unsandboxed: flag when tool's state does NOT hold the file, none when it does.
    let bare_present = Agy.launch(&rig.run(Some(CONVERSATION_ID), false), &rig.host).unwrap();
    assert!(!bare_present.args.iter().any(|a| a == "--conversation"));
    let bare_missing = Agy.launch(&rig.run(Some("other-id-123"), false), &rig.host).unwrap();
    assert!(bare_missing.args.windows(2).any(|w| w == ["--conversation", "other-id-123"]));

    // Id holding '/': never the flag.
    let slash = Agy.launch(&rig.run(Some("../escape"), false), &rig.host).unwrap();
    assert!(!slash.args.iter().any(|a| a == "--conversation"));

    // Parse then end on gone.jsonl, exit 1.
    let mut state = ParseState::new();
    let events = feed(&fixture("gone.jsonl"), &mut state);
    assert!(!events.iter().any(|e| matches!(e, SessionEvent::Started { .. })));
    assert!(!events.iter().any(|e| matches!(e, SessionEvent::Error(SessionError::Api(_)))));
    assert_eq!(
        Agy.end(&state, ExitInfo { code: Some(1), signal: None }),
        SessionEnd::Blocked {
            tool: "session".to_owned(),
            reason: format!("conversation \"{CONVERSATION_ID}\" not found"),
        }
    );
}

#[test]
fn t16_subagent_step() {
    let mut state = ParseState::new();
    let head: String = fixture("ok.jsonl").lines().take(3).collect::<Vec<_>>().join("\n");
    feed(&head, &mut state);
    let usage_before = state.usage.clone();

    let subagent_lines = concat!(
        r#"{"event":"step_update","step_update":{"conversation_id":"00000000-0000-4000-8000-000000000001","step_index":2,"state":"ACTIVE","step_type":"subagent","tool_name":"invoke_subagent","subagent_info":{"subagents":[{"type_name":"self","role":"Command Runner","initial_prompt":"run"}]}}}"#,
        "\n",
        r#"{"event":"step_update","step_update":{"conversation_id":"00000000-0000-4000-8000-000000000001","step_index":2,"state":"DONE","step_type":"subagent","tool_name":"invoke_subagent","duration_seconds":1.3,"subagent_info":{"subagents":[{"type_name":"self","role":"Command Runner","initial_prompt":"run","conversation_id":"00000000-0000-4000-8000-000000000002"}]}}}"#,
    );
    let events = feed(subagent_lines, &mut state);
    assert_eq!(
        events,
        vec![
            SessionEvent::Step(Step::Does {
                id: "2".to_owned(),
                action: Action::Uses { tool: "invoke_subagent".to_owned() },
            }),
            SessionEvent::Step(Step::Answers {
                id: "2".to_owned(),
                output: String::new(),
                ok: true
            }),
        ]
    );
    assert_eq!(state.usage, usage_before);
}

#[test]
fn a_command_that_failed_is_told_without_its_envelope() {
    let ended = |info: Value| {
        let line = json!({ "event": "step_update", "step_update": {
            "step_index": 7, "state": "DONE", "step_type": "tool", "tool_name": "run_command",
            "tool_info": info,
        } });
        let events = Agy.parse(&line.to_string(), &mut ParseState::new());
        let [SessionEvent::Step(Step::Answers { id, output, ok })] = events.as_slice() else {
            panic!("{events:?}")
        };
        assert_eq!(id, "7");
        (output.clone(), *ok)
    };
    let long = "Duration: 34s\nCommand exited with code 1.\n\nCommand output:\n1 failed\n";
    assert_eq!(ended(json!({ "output": long })), ("1 failed\n".to_owned(), false));
    assert_eq!(ended(json!({ "output": "154 lines" })), ("154 lines".to_owned(), true));
    let refused = json!({ "error": { "type": "TOOL_ERROR", "message": "file does not exist" } });
    assert_eq!(ended(refused), ("file does not exist".to_owned(), false));
}

#[test]
fn c50_t03_parse_quota_on_fixture() {
    let raw = include_str!("fixtures/agy-usage.json");
    let readings = parse_quota(raw);
    assert_eq!(readings.len(), 4, "{readings:?}");
    assert_eq!(readings[0].name, "alpha-weekly");
    assert_eq!(readings[0].label.as_deref(), Some("Alpha — weekly"));
    assert!((readings[0].used.unwrap() - 0.11).abs() < 1e-12, "{:?}", readings[0].used);
    assert!(readings[0].reset_at.is_some());

    assert_eq!(readings[1].name, "alpha-5h");
    assert_eq!(readings[1].label.as_deref(), Some("Alpha — 5h"));
    assert!((readings[1].used.unwrap() - 0.02).abs() < 1e-12, "{:?}", readings[1].used);
    assert_eq!(readings[1].reset_at, None);

    assert_eq!(readings[2].name, "beta-weekly");
    assert!((readings[2].used.unwrap() - 0.25).abs() < 1e-12, "{:?}", readings[2].used);
    assert!(readings[2].reset_at.is_some());

    assert_eq!(readings[3].name, "beta-5h");
    assert!((readings[3].used.unwrap() - 0.0).abs() < 1e-12, "{:?}", readings[3].used);
    assert!(readings[3].reset_at.is_some());

    assert!(parse_quota("not json").is_empty());
    assert!(parse_quota(r#"{"status":"SUCCESS"}"#).is_empty());
}

#[test]
fn c50_t04_parse_quota_utc_instants() {
    let json_with = |reset: &str| {
        serde_json::json!({
            "command": {
                "name": "usage",
                "data": {
                    "groups": [{
                        "name": "Alpha",
                        "buckets": [{
                            "id": "alpha-5h",
                            "window": "5h",
                            "remaining_fraction": 0.5,
                            "reset_time": reset,
                        }]
                    }]
                }
            }
        })
        .to_string()
    };

    // 2026-12-24T17:48:09Z -> 1798134489 seconds -> 1798134489000 ms
    let valid = parse_quota(&json_with("2026-12-24T17:48:09Z"));
    assert_eq!(
        valid,
        vec![QuotaReading {
            name: "alpha-5h".into(),
            label: Some("Alpha — 5h".into()),
            used: Some(0.5),
            reset_at: Some(1_798_134_489_000),
            status: None,
        }]
    );

    let with_offset = parse_quota(&json_with("2026-12-24T17:48:09+01:00"));
    assert_eq!(with_offset[0].reset_at, None);

    let without_seconds = parse_quota(&json_with("2026-12-24T17:48Z"));
    assert_eq!(without_seconds[0].reset_at, None);
}
