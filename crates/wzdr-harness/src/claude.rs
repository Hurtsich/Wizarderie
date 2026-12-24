//! The Claude Code adapter (plan §10.4, measures M4–M7 and M12–M15).

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wzdr_core::model::Usage;
use wzdr_core::ops::QuotaReading;
use wzdr_core::transcript::{Action, Step};
use wzdr_sandbox::{Access, Mount, SandboxNeeds};

use crate::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, LeadSpec,
    ParseState, Probe, RunContext, SessionEnd, SessionError, SessionEvent, Steer,
};
use wzdr_core::ports::HarnessReason;

/// Where the resolved binary shows inside the sandbox.
pub const GUEST_PROGRAM: &str = "/opt/claude/claude";
/// The adapter's state folder under `WZDR_HOME`, handed over as `CLAUDE_CONFIG_DIR`.
pub const STATE_DIR: &str = "harness/claude-code";
/// The long-lived token of mode `token_file`, under `WZDR_HOME`.
pub const TOKEN_FILE: &str = "harness/claude-code/token";

const CONFIG_VAR: &str = "CLAUDE_CONFIG_DIR";
const TOKEN_VAR: &str = "CLAUDE_CODE_OAUTH_TOKEN";
const TOKEN_MODE: &str = "token_file";
/// What a login of mode `config_dir` leaves in the state folder.
const LOGIN_FILE: &str = ".credentials.json";
const LOGIN_HINT: &str = "run `wzdr harness login claude-code`";
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
/// Said of a refusal the stream gave no words for.
const NOBODY_TO_ASK: &str = "nobody was there to grant the permission";

/// Reading, writing, searching and the shell: every role's built-in tools.
const TOOLS: &str = "Bash,Read,Edit,Write,Glob,Grep";
/// The researcher's, which adds the web.
const RESEARCH_TOOLS: &str = "Bash,Read,Edit,Write,Glob,Grep,WebSearch,WebFetch";
const RESEARCHER: &str = "researcher";

/// Claude Code adapter.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeCode;

fn state_dir(host: &HostEnv) -> PathBuf {
    host.home.join(STATE_DIR)
}

/// The program: the override (a path, or a name looked up), else `claude` in `host.path`.
fn program(host: &HostEnv) -> Option<PathBuf> {
    let name = host.program_override.as_deref().unwrap_or("claude");
    if name.contains('/') {
        let path = PathBuf::from(name);
        return path.is_file().then_some(path);
    }
    host.path.iter().map(|dir| dir.join(name)).find(|path| path.is_file())
}

fn installed(host: &HostEnv) -> Result<PathBuf, HarnessError> {
    program(host).ok_or_else(|| {
        HarnessError::NotInstalled("claude-code is not installed: no `claude` program found".into())
    })
}

fn config_env(host: &HostEnv) -> (String, String) {
    (CONFIG_VAR.to_owned(), state_dir(host).to_string_lossy().into_owned())
}

fn token(host: &HostEnv) -> Option<String> {
    let text = fs::read_to_string(host.home.join(TOKEN_FILE)).ok()?;
    let token = text.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

fn logged_in(host: &HostEnv) -> bool {
    if host.auth_mode.as_deref() == Some(TOKEN_MODE) {
        token(host).is_some()
    } else {
        state_dir(host).join(LOGIN_FILE).is_file()
    }
}

/// `claude --version`, bounded: a program that hangs must not hold the caller.
fn version(program: &Path, host: &HostEnv) -> Option<String> {
    let (name, value) = config_env(host);
    let mut child = Command::new(program)
        .arg("--version")
        .env(name, value)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    let first = out.split_whitespace().next()?;
    (status.success() && first.starts_with(|c: char| c.is_ascii_digit())).then(|| first.to_owned())
}

fn uuid_v4() -> Result<String, HarnessError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| HarnessError::Io(e.to_string()))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

/// The settings of an agent's run: no account skills, no shared memory, no commit trailer.
fn run_settings() -> String {
    json!({
        "syncClaudeAiSkills": false,
        "autoMemoryEnabled": false,
        "includeCoAuthoredBy": false,
        "attribution": { "commit": "", "pr": "" },
    })
    .to_string()
}

/// The tools a turn was refused, from the `result` line.
fn denials(line: &Value) -> Vec<String> {
    let mut tools: Vec<String> = Vec::new();
    for denial in line["permission_denials"].as_array().into_iter().flatten() {
        let tool = denial["tool_name"].as_str().unwrap_or("unknown tool").to_owned();
        if !tools.contains(&tool) {
            tools.push(tool);
        }
    }
    tools
}

fn usage(line: &Value, cost_before: Option<f64>) -> Usage {
    let count = |name: &str| line["usage"][name].as_u64().unwrap_or(0);
    let cost_usd = line["total_cost_usd"].as_f64().map(|total| match cost_before {
        Some(before) => (total - before).max(0.0),
        None => total,
    });
    Usage {
        input_tokens: count("input_tokens"),
        output_tokens: count("output_tokens"),
        cache_read_tokens: count("cache_read_input_tokens"),
        cache_write_tokens: count("cache_creation_input_tokens"),
        cost_usd,
    }
}

fn assistant(line: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    let content = line["message"]["content"].as_array();
    let blocks = || content.into_iter().flatten();
    let mut events = Vec::new();
    if let Some(kind) = line["error"].as_str() {
        let text = blocks().find_map(|b| b["text"].as_str()).unwrap_or(kind).to_owned();
        let error = match kind {
            "authentication_failed" => SessionError::Auth(text),
            _ => SessionError::Api(text),
        };
        state.last_error = Some(error.clone());
        events.push(SessionEvent::Error(error));
    }
    // The words of a refusal are the error's, told once.
    let refused = !events.is_empty();
    for block in blocks() {
        match block["type"].as_str() {
            Some("text") if !refused => {
                let text = block["text"].as_str().unwrap_or_default().to_owned();
                events.push(SessionEvent::Step(Step::Says { text, more: false }));
            }
            Some("tool_use") => events.push(SessionEvent::Step(Step::Does {
                id: block["id"].as_str().unwrap_or_default().to_owned(),
                action: action(block["name"].as_str().unwrap_or("tool"), &block["input"]),
            })),
            _ => {}
        }
    }
    events
}

/// What a tool of Claude Code is called for.
fn action(tool: &str, input: &Value) -> Action {
    let word = |key: &str| input[key].as_str().map(str::to_owned);
    let known = match tool {
        "Bash" => word("command").map(|c| Action::runs(&c, input["description"].as_str())),
        "Read" => word("file_path").map(|path| Action::Reads { path }),
        "Edit" | "Write" => word("file_path").map(|path| Action::Edits { path }),
        "Glob" | "Grep" => word("pattern").map(|pattern| Action::Searches { pattern }),
        "WebSearch" => word("query").map(|what| Action::Browses { what }),
        "WebFetch" => word("url").map(|what| Action::Browses { what }),
        _ => None,
    };
    known.unwrap_or_else(|| Action::Uses { tool: tool.to_owned() })
}

/// The answers of the tools, which come back as the user's words.
fn answers(line: &Value) -> Vec<SessionEvent> {
    let blocks = line["message"]["content"].as_array().into_iter().flatten();
    blocks
        .filter(|block| block["type"] == "tool_result")
        .filter_map(|block| {
            let id = block["tool_use_id"].as_str()?.to_owned();
            let output = match &block["content"] {
                Value::String(text) => text.clone(),
                Value::Array(parts) => {
                    let texts: Vec<&str> =
                        parts.iter().filter_map(|p| p["text"].as_str()).collect();
                    texts.join("\n")
                }
                _ => String::new(),
            };
            let ok = block["is_error"] != true;
            Some(SessionEvent::Step(Step::Answers { id, output, ok }))
        })
        .collect()
}

fn rate_limit(line: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    let info = &line["rate_limit_info"];
    let Some(status) = info["status"].as_str() else {
        return Vec::new();
    };
    // Seconds on the wire, milliseconds on the board.
    let reset_at = info["resetsAt"].as_i64().map(|seconds| seconds.saturating_mul(1000));
    // `allowed_warning` is a limit coming near, not one reached.
    let limited = !status.starts_with("allowed");
    state.limit_reset_at = if limited { reset_at } else { None };
    state.scratch["limited"] = Value::Bool(limited);
    let mut events = vec![SessionEvent::RateLimit { status: status.to_owned(), reset_at }];
    if let Some(windows) = info["unifiedWindows"].as_object() {
        for (name, window) in windows {
            if !window.is_object() {
                continue;
            }
            let Some(used) = window["utilization"].as_f64() else {
                continue;
            };
            let reset_at = window["resetsAt"].as_i64().map(|seconds| seconds.saturating_mul(1000));
            let status = window["status"].as_str().map(str::to_owned);
            events.push(SessionEvent::Quota(QuotaReading {
                name: name.clone(),
                label: None,
                used: Some(used),
                reset_at,
                status,
            }));
        }
    } else if let Some(name) = info["rateLimitType"].as_str() {
        events.push(SessionEvent::Quota(QuotaReading {
            name: name.to_owned(),
            label: None,
            used: None,
            reset_at,
            status: Some(status.to_owned()),
        }));
    }
    events
}

fn result(line: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    // What a resume after a kill prints before the real turn (M6).
    if line["num_turns"].as_u64() == Some(0) {
        return Vec::new();
    }
    state.turns = state.turns.saturating_add(1);
    state.usage = usage(line, state.cost_before);
    let mut events = vec![SessionEvent::Usage(state.usage.clone())];
    let failed = line["is_error"].as_bool().unwrap_or(false);
    let refused = denials(line);
    if !refused.is_empty() {
        // Kept for the life of the process: a later clean turn does not undo a refusal (M14).
        state.scratch["refused"] = Value::String(refused.join(", "));
    }
    if failed {
        let detail = line["result"]
            .as_str()
            .or_else(|| line["subtype"].as_str())
            .unwrap_or("the turn ended with an error")
            .to_owned();
        if state.scratch["limited"] == Value::Bool(true) {
            if !matches!(state.last_error, Some(SessionError::Auth(_))) {
                state.last_error = Some(SessionError::Limit(detail));
            }
        } else if state.last_error.is_none() {
            state.last_error = Some(SessionError::Api(detail));
        }
    } else {
        // The turn went through: an earlier error of this process was recovered from.
        state.last_error = None;
    }
    events.push(SessionEvent::TurnEnded { ok: !failed && refused.is_empty() });
    events
}

impl Harness for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn probe(&self, host: &HostEnv) -> Probe {
        let unavailable = |version, reason, detail: String| Probe {
            available: false,
            version,
            detail,
            reason: Some(reason),
        };
        let program = match installed(host) {
            Ok(program) => program,
            Err(error) => {
                return unavailable(None, HarnessReason::NotInstalled, error.to_string());
            }
        };
        let Some(version) = version(&program, host) else {
            let detail = "`claude --version` gave no version".to_owned();
            return unavailable(None, HarnessReason::NoVersion, detail);
        };
        if !logged_in(host) {
            return unavailable(Some(version), HarnessReason::NotSignedIn, LOGIN_HINT.to_owned());
        }
        let detail = program.display().to_string();
        Probe { available: true, version: Some(version), detail, reason: None }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::Stdin, resume: true, usage: true, needs_network: true }
    }

    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds {
        let mut mounts = Vec::new();
        if let Some(program) = program(host) {
            mounts.push(Mount {
                host: fs::canonicalize(&program).unwrap_or(program),
                guest: PathBuf::from(GUEST_PROGRAM),
                access: Access::ReadOnly,
            });
        }
        let state = state_dir(host);
        mounts.push(Mount { host: state.clone(), guest: state, access: Access::ReadWrite });
        SandboxNeeds { mounts, env: vec![config_env(host)], network: true }
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Ok(())
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        let on_host = installed(host)?;
        let not_logged_in = || HarnessError::NotLoggedIn(LOGIN_HINT.to_owned());
        if !state_dir(host).is_dir() {
            return Err(not_logged_in());
        }
        let mut env = run.env.clone();
        // Also without a sandbox: never the user's own configuration.
        env.push(config_env(host));
        if host.auth_mode.as_deref() == Some(TOKEN_MODE) {
            env.push((TOKEN_VAR.to_owned(), token(host).ok_or_else(not_logged_in)?));
        }
        let (session_flag, session) = match &run.resume {
            Some(session) => ("--resume", session.clone()),
            None => ("--session-id", uuid_v4()?),
        };
        let mode = if run.sandboxed { "bypassPermissions" } else { "auto" };
        let mut args: Vec<String> = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            session_flag,
            session.as_str(),
            "--permission-mode",
            mode,
            "--strict-mcp-config",
            "--append-system-prompt",
            run.role.prompt.as_str(),
        ]
        .map(str::to_owned)
        .into();
        for (flag, value) in [("--model", &run.role.model), ("--effort", &run.role.effort)] {
            if let Some(value) = value {
                args.extend([flag.to_owned(), value.clone()]);
            }
        }
        let tools = if run.role.name == RESEARCHER { RESEARCH_TOOLS } else { TOOLS };
        // `--tools` is what restricts; `--allowedTools` is what lets them run under `auto`.
        args.extend(
            [
                "--tools",
                tools,
                "--allowedTools",
                tools,
                "--disable-slash-commands",
                "--settings",
                &run_settings(),
            ]
            .map(str::to_owned),
        );
        let program = if run.sandboxed { PathBuf::from(GUEST_PROGRAM) } else { on_host };
        let stdin = self.encode_message(&run.first_message);
        Ok(CommandSpec { program, args, env, stdin })
    }

    fn encode_message(&self, text: &str) -> Vec<u8> {
        let message = json!({ "type": "user", "message": { "role": "user", "content": text } });
        let mut bytes = message.to_string().into_bytes();
        bytes.push(b'\n');
        bytes
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        if !state.scratch.is_object() {
            state.scratch = json!({});
        }
        match line["type"].as_str() {
            // `init` comes again at each turn.
            Some("system") if line["subtype"] == "init" && state.session.is_none() => {
                let Some(session) = line["session_id"].as_str() else {
                    return Vec::new();
                };
                state.session = Some(session.to_owned());
                vec![SessionEvent::Started { session: session.to_owned() }]
            }
            // The words of the first refusal of the process; the `result` line only names the tools.
            Some("system") if line["subtype"] == "permission_denied" => {
                if state.scratch["why"].is_null() {
                    state.scratch["why"] = line["message"].clone();
                }
                Vec::new()
            }
            Some("assistant") => assistant(&line, state),
            Some("user") => answers(&line),
            Some("rate_limit_event") => rate_limit(&line, state),
            Some("result") => result(&line, state),
            _ => Vec::new(),
        }
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        match &state.last_error {
            // The provider's, which holds for every card: they come before this card's refusal.
            Some(SessionError::Auth(detail)) => SessionEnd::AuthFailed { detail: detail.clone() },
            Some(SessionError::Limit(detail)) => {
                SessionEnd::UsageLimit { reset_at: state.limit_reset_at, detail: detail.clone() }
            }
            // A `success` with a refusal is not one, and a failure after a refusal is read as its
            // consequence.
            _ if let Some(tool) = state.scratch["refused"].as_str() => SessionEnd::Blocked {
                tool: tool.to_owned(),
                reason: state.scratch["why"].as_str().unwrap_or(NOBODY_TO_ASK).to_owned(),
            },
            Some(SessionError::Api(detail)) => SessionEnd::ApiError { detail: detail.clone() },
            None if exit.signal.is_none() && exit.code == Some(0) && state.turns > 0 => {
                SessionEnd::Completed
            }
            None => SessionEnd::Crashed {
                detail: format!(
                    "claude ended early (exit {:?}, signal {:?})",
                    exit.code, exit.signal
                ),
            },
        }
    }

    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        let program = installed(host)?;
        let settings = lead.home.join("lead/claude-settings.json");
        let hooks = json!({ "hooks": { "Stop": [
            { "hooks": [{ "type": "command", "command": lead.hook_command }] }
        ] } });
        let mut args = vec![
            "--settings".to_owned(),
            settings.to_string_lossy().into_owned(),
            "--append-system-prompt".to_owned(),
            lead.prompt.clone(),
        ];
        if let Some(session) = &lead.resume {
            args.extend(["--resume".to_owned(), session.clone()]);
        }
        Ok(LeadSpec {
            program,
            args,
            env: lead.env.clone(),
            files: vec![(settings, hooks.to_string())],
            resumed: lead.resume.is_some(),
        })
    }

    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        Some(CommandSpec {
            program: program(host)?,
            args: vec!["auth".to_owned(), "login".to_owned()],
            env: vec![config_env(host)],
            stdin: Vec::new(),
        })
    }
}
