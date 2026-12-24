//! The Antigravity (`agy`) adapter (plan of I3 §10.4, measures Q2 and X3).
//!
//! `agy` reads its state from `HOME`, keeps its login in a single file when asked by
//! `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, and runs in the sandbox with `--dangerously-skip-permissions`
//! and a `PreInvocation` plug-in given through `--add-dir`.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wzdr_core::model::Timestamp;
use wzdr_core::ops::QuotaReading;
use wzdr_core::transcript::{Action, Step};
use wzdr_sandbox::{Access, Mount, SandboxNeeds};

use crate::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, LeadSpec,
    ParseState, Probe, RunContext, SessionEnd, SessionError, SessionEvent, Steer,
};
use wzdr_core::ports::HarnessReason;

/// The lowest version measured (GC30).
pub const MIN_VERSION: &str = "1.5.28";
/// The adapter's state folder under `WZDR_HOME`.
pub const STATE_DIR: &str = "harness/agy/home";
/// Where the resolved binary shows inside the sandbox.
pub const GUEST_PROGRAM: &str = "/opt/agy/agy";
/// Maximum prompt bytes passed directly as the `-p` argument.
pub const ARG_MAX: usize = 60_000;

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const SANDBOX_HOME: &str = "/home/agent";
const STATE_SUBDIRS: [&str; 3] = [".gemini", ".config/antigravity", ".cache/antigravity"];

const FILE_TOKEN_VAR: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
const DISABLE_UPDATE_VAR: &str = "AGY_CLI_DISABLE_AUTO_UPDATE";
const BASH_ENV_VAR: &str = "BASH_ENV";

const PLUGIN_NAME: &str = "wzdr-steer";
const LEAD_PLUGIN_NAME: &str = "wzdr-lead";
const LOGIN_HINT: &str = "run `wzdr harness login agy`";
const NOBODY_TO_ASK: &str = "nobody was there to grant the permission";
const ADAPTER_SENTENCE: &str = "Before you end your turn, stop every command you started that does \
    not end by itself — a server, a watcher: this session does not end while one of them runs.";

const BASH_ENV_BODY: &str = "\
# A command of the session has no terminal to read: its input is empty.
if [ -t 0 ]; then exec < /dev/null; fi
unset BASH_ENV
";

/// Adapter of `agy`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Agy;

fn tool_home(host: &HostEnv) -> PathBuf {
    host.home.join(STATE_DIR)
}

fn program(host: &HostEnv) -> Option<PathBuf> {
    let name = host.program_override.as_deref().unwrap_or("agy");
    if name.contains('/') {
        let path = PathBuf::from(name);
        return path.is_file().then_some(path);
    }
    host.path.iter().map(|dir| dir.join(name)).find(|path| path.is_file())
}

fn installed(host: &HostEnv) -> Result<PathBuf, HarnessError> {
    program(host).ok_or_else(|| {
        HarnessError::NotInstalled("agy is not installed: no `agy` program found".into())
    })
}

fn io_error(what: &str, path: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Io(format!("{what} {}: {error}", path.display()))
}

fn make_dir(path: &Path) -> Result<(), HarnessError> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|e| io_error("cannot make", path, &e))
}

fn write_file(path: &Path, bytes: &[u8], mode: u32) -> Result<(), HarnessError> {
    if let Some(folder) = path.parent() {
        make_dir(folder)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(mode)
        .open(path)
        .map_err(|e| io_error("cannot write", path, &e))?;
    file.write_all(bytes).map_err(|e| io_error("cannot write", path, &e))?;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| io_error("cannot write", path, &e))
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn run_probe_cmd(program: &Path, args: &[&str], env: &[(&str, &str)]) -> Option<(bool, String)> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().ok()?;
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
    Some((status.success(), out))
}

fn version(program: &Path) -> Option<String> {
    let (ok, out) = run_probe_cmd(program, &["--version"], &[(DISABLE_UPDATE_VAR, "true")])?;
    if !ok {
        return None;
    }
    out.split_whitespace().find_map(|word| {
        let number = word.strip_prefix('v').unwrap_or(word);
        let whole = number.split('.').count() >= 2
            && number
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
        whole.then(|| number.to_owned())
    })
}

fn numbers(version: &str) -> Vec<u64> {
    version.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

fn at_least(version: &str, minimum: &str) -> bool {
    let (mut have, mut need) = (numbers(version), numbers(minimum));
    let length = have.len().max(need.len());
    have.resize(length, 0);
    need.resize(length, 0);
    have >= need
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Returns the session id to pass to `--conversation`, or `None` when a new session must start
/// (either no resume was requested, the id is invalid, or the conversation file is absent/wrong side).
fn resumed_session<'a>(run: &'a RunContext, host: &HostEnv) -> Option<&'a str> {
    let id = run.resume.as_deref()?;
    if !valid_session_id(id) {
        return None;
    }
    let in_tool_state = tool_home(host)
        .join(".gemini/antigravity-cli/conversations")
        .join(format!("{id}.db"))
        .is_file();
    if run.sandboxed == in_tool_state { Some(id) } else { None }
}

fn prompt_file(run: &RunContext) -> PathBuf {
    run.run_dir.join("harness/prompt.md")
}

fn bash_env_file(run: &RunContext) -> PathBuf {
    run.run_dir.join("harness/bash-env")
}

fn join_prompt_parts(role_prompt: &str, parts: &[&str]) -> String {
    let mut all = Vec::new();
    if !role_prompt.trim().is_empty() {
        all.push(role_prompt);
    }
    all.push(ADAPTER_SENTENCE);
    all.extend_from_slice(parts);
    all.join("\n\n")
}

fn prompt_text(run: &RunContext, host: &HostEnv) -> String {
    let fell_back = run.resume.is_some() && resumed_session(run, host).is_none();
    if fell_back {
        let context_prompt = run.context_dir.join("prompt.md");
        let recovery = format!(
            "Read {} first: it is your card, as this run was told of it.",
            context_prompt.display()
        );
        join_prompt_parts(&run.role.prompt, &[&recovery, &run.first_message])
    } else {
        join_prompt_parts(&run.role.prompt, &[&run.first_message])
    }
}

fn short_prompt_text(run: &RunContext) -> String {
    let pointer = format!("Read {} whole before anything else.", prompt_file(run).display());
    join_prompt_parts(&run.role.prompt, &[&pointer])
}

fn plugin_json(name: &str) -> String {
    json!({ "name": name, "version": "1.0.0" }).to_string()
}

fn steer_hooks_json() -> String {
    json!({
        PLUGIN_NAME: {
            "PreInvocation": [{
                "type": "command",
                "command": "wzdr hook steer --format agy",
                "timeout": 5
            }]
        }
    })
    .to_string()
}

fn lead_hooks_json(hook_command: &str) -> String {
    json!({
        LEAD_PLUGIN_NAME: {
            "Stop": [{
                "type": "command",
                "command": format!("{hook_command} --format agy"),
                "timeout": 5
            }]
        }
    })
    .to_string()
}

/// Parses a duration such as `38m3s`, `1h2m3s`, `45s`, or `2h` into milliseconds.
fn parse_duration_ms(text: &str) -> Option<i64> {
    let token = text.split(|c: char| c.is_whitespace() || c == '.' || c == ',').next()?;
    if token.is_empty() {
        return None;
    }
    let mut total_secs: i64 = 0;
    let mut current: i64 = 0;
    let mut has_digit = false;
    let mut has_unit = false;
    for ch in token.chars() {
        if let Some(d) = ch.to_digit(10) {
            has_digit = true;
            current = current.saturating_mul(10).saturating_add(i64::from(d));
        } else if has_digit {
            let mult = match ch {
                'h' | 'H' => 3600,
                'm' | 'M' => 60,
                's' | 'S' => 1,
                _ => return None,
            };
            total_secs = total_secs.saturating_add(current.saturating_mul(mult));
            current = 0;
            has_digit = false;
            has_unit = true;
        } else {
            return None;
        }
    }
    if has_digit || !has_unit {
        return None;
    }
    Some(total_secs.saturating_mul(1000))
}

fn parse_reset_at(error: &str, now: i64) -> Option<i64> {
    let lower = error.to_ascii_lowercase();
    let idx = lower.find("resets in ")?;
    let rest = &error[idx + "resets in ".len()..];
    parse_duration_ms(rest).map(|ms| now.saturating_add(ms))
}

fn days_in_month(year: i64, month: u32) -> u32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Reads a UTC instant ending in `Z` (`YYYY-MM-DDTHH:MM:SSZ`); anything else is no instant.
fn parse_utc_z(text: &str) -> Option<Timestamp> {
    let body = text.strip_suffix('Z')?;
    let (date, time) = body.split_once('T')?;
    let mut date_parts = date.split('-');
    let (y_s, m_s, d_s) = (date_parts.next()?, date_parts.next()?, date_parts.next()?);
    if date_parts.next().is_some()
        || y_s.len() != 4
        || m_s.len() != 2
        || d_s.len() != 2
        || !y_s.bytes().chain(m_s.bytes()).chain(d_s.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut time_parts = time.split(':');
    let (h_s, min_s, s_s) = (time_parts.next()?, time_parts.next()?, time_parts.next()?);
    if time_parts.next().is_some()
        || h_s.len() != 2
        || min_s.len() != 2
        || s_s.len() != 2
        || !h_s.bytes().chain(min_s.bytes()).chain(s_s.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let year: i64 = y_s.parse().ok()?;
    let month: u32 = m_s.parse().ok()?;
    let day: u32 = d_s.parse().ok()?;
    let hour: i64 = h_s.parse().ok()?;
    let minute: i64 = min_s.parse().ok()?;
    let second: i64 = s_s.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let secs = days.checked_mul(86_400)? + hour * 3_600 + minute * 60 + second;
    secs.checked_mul(1_000)
}

/// Parses `agy usage --json` output into one [`QuotaReading`] per bucket (plan §10.1).
pub fn parse_quota(output: &str) -> Vec<QuotaReading> {
    let Ok(root) = serde_json::from_str::<Value>(output) else {
        return Vec::new();
    };
    let Some(groups) = root["command"]["data"]["groups"].as_array() else {
        return Vec::new();
    };
    let mut readings = Vec::new();
    for group in groups {
        let family = group["name"].as_str();
        let Some(buckets) = group["buckets"].as_array() else {
            continue;
        };
        for bucket in buckets {
            let Some(name) = bucket["id"].as_str().filter(|id| !id.is_empty()) else {
                continue;
            };
            let label = match (family, bucket["window"].as_str()) {
                (Some(family), Some(window)) => Some(format!("{family} — {window}")),
                (None, Some(window)) => Some(window.to_owned()),
                (Some(family), None) => Some(family.to_owned()),
                (None, None) => None,
            };
            let used =
                bucket["remaining_fraction"].as_f64().map(|left| (1.0 - left).clamp(0.0, 1.0));
            let reset_at = bucket["reset_time"].as_str().and_then(parse_utc_z);
            readings.push(QuotaReading {
                name: name.to_owned(),
                label,
                used,
                reset_at,
                status: None,
            });
        }
    }
    readings
}

fn parse_step_update(step: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    let step_state = step["state"].as_str();
    let step_type = step["step_type"].as_str();
    match (step_state, step_type) {
        (Some("ACTIVE"), Some("tool" | "subagent")) => {
            let Some(name) = step["tool_name"].as_str().filter(|s| !s.is_empty()) else {
                return Vec::new();
            };
            vec![SessionEvent::Step(Step::Does {
                id: step["step_index"].to_string(),
                action: action(name, &step["tool_info"]["parameters"]),
            })]
        }
        (Some("DONE" | "ERROR"), Some("tool" | "subagent")) => {
            let info = &step["tool_info"];
            let error = info["error"]["message"].as_str().or_else(|| info["error"].as_str());
            let (output, ok) = match error {
                Some(error) => (error.to_owned(), false),
                None => answer(info["output"].as_str().unwrap_or_default()),
            };
            let ok = ok && step_state != Some("ERROR");
            vec![SessionEvent::Step(Step::Answers {
                id: step["step_index"].to_string(),
                output,
                ok,
            })]
        }
        (Some("ACTIVE"), Some("agent_response")) => says(step, state),
        (Some("DONE"), Some("agent_response")) => {
            let mut events = says(step, state);
            let Some(usage) = step["usage"].as_object() else {
                return events;
            };
            let count = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            state.usage.input_tokens =
                state.usage.input_tokens.saturating_add(count("input_tokens"));
            state.usage.output_tokens =
                state.usage.output_tokens.saturating_add(count("output_tokens"));
            state.usage.cache_read_tokens =
                state.usage.cache_read_tokens.saturating_add(count("cache_read_tokens"));
            events.push(SessionEvent::Usage(state.usage.clone()));
            events
        }
        _ => Vec::new(),
    }
}

/// The words of a response, which come by pieces under one step.
fn says(step: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    let Some(text) = step["text_delta"].as_str().filter(|text| !text.is_empty()) else {
        return Vec::new();
    };
    let more = state.scratch["saying"] == step["step_index"];
    state.scratch["saying"] = step["step_index"].clone();
    vec![SessionEvent::Step(Step::Says { text: text.to_owned(), more })]
}

/// What a tool of agy is called for.
fn action(tool: &str, input: &Value) -> Action {
    let word = |key: &str| input[key].as_str().map(str::to_owned);
    let known = match tool {
        "run_command" => word("CommandLine").map(|command| Action::runs(&command, None)),
        "read_file" => word("Path").map(|path| Action::Reads { path }),
        "edit_file" | "write_file" => word("Path").map(|path| Action::Edits { path }),
        _ => None,
    };
    known.unwrap_or_else(|| Action::Uses { tool: tool.to_owned() })
}

/// The answer of a tool, and whether it went through: a command's opens on how long it took, when it
/// was long, then on its exit code.
fn answer(raw: &str) -> (String, bool) {
    let timed = raw.strip_prefix("Duration: ").and_then(|rest| rest.split_once('\n'));
    let Some(rest) = timed.map_or(raw, |(_, rest)| rest).strip_prefix("Command exited with code ")
    else {
        return (raw.to_owned(), true);
    };
    let (code, rest) = rest.split_once('\n').unwrap_or((rest, ""));
    let output = rest.trim_start_matches('\n');
    let output = output.strip_prefix("Command output:\n").unwrap_or(output);
    (output.to_owned(), code.trim_end_matches('.') == "0")
}

fn parse_result(res: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    state.turns = state.turns.saturating_add(1);
    let mut refused = Vec::new();
    for item in res["denied_actions"].as_array().into_iter().flatten() {
        let action = item["action"].as_str().unwrap_or("unknown tool").to_owned();
        if !refused.contains(&action) {
            refused.push(action);
        }
    }
    if !refused.is_empty() {
        state.scratch["refused"] = Value::String(refused.join(", "));
    }

    let mut events = Vec::new();
    // The line holds the words of the whole turn again: told here only when none was before.
    let reply = res["response"].as_str().unwrap_or_default().trim();
    if state.scratch["saying"].is_null() && !reply.is_empty() {
        events.push(SessionEvent::Step(Step::Says { text: reply.to_owned(), more: false }));
    }
    state.scratch["saying"] = Value::Null;
    let status = res["status"].as_str().unwrap_or("");
    if status == "ERROR" {
        let error = res["error"].as_str().unwrap_or("");
        let finished_reason = res["finished_reason"].as_str().unwrap_or("");
        if finished_reason == "interrupted" {
            state.last_error = None;
        } else {
            let lower = error.to_ascii_lowercase();
            if lower.contains("authentication") {
                let err = SessionError::Auth(error.to_owned());
                state.last_error = Some(err.clone());
                events.push(SessionEvent::Error(err));
            } else if lower.contains("quota")
                || lower.contains("resource_exhausted")
                || lower.contains("429")
            {
                state.limit_reset_at = parse_reset_at(error, state.now);
                let err = SessionError::Limit(error.to_owned());
                state.last_error = Some(err.clone());
                events.push(SessionEvent::Error(err));
            } else if lower.starts_with("conversation") && state.session.is_none() {
                state.scratch["gone"] = Value::String(error.to_owned());
                state.last_error = None;
            } else {
                let detail = error.lines().next().unwrap_or(error).to_owned();
                let err = SessionError::Api(detail);
                state.last_error = Some(err.clone());
                events.push(SessionEvent::Error(err));
            }
        }
    } else {
        state.last_error = None;
    }
    let ok = status == "SUCCESS" && refused.is_empty();
    events.push(SessionEvent::TurnEnded { ok });
    events
}

impl Harness for Agy {
    fn id(&self) -> &'static str {
        "agy"
    }

    fn probe(&self, host: &HostEnv) -> Probe {
        let unavailable = |version, reason, detail: String| Probe {
            available: false,
            version,
            detail,
            reason: Some(reason),
        };
        let Some(program) = program(host) else {
            let detail = "agy is not installed: no `agy` program found".into();
            return unavailable(None, HarnessReason::NotInstalled, detail);
        };
        let Some(version) = version(&program) else {
            let detail = "`agy --version` gave no version".into();
            return unavailable(None, HarnessReason::NoVersion, detail);
        };
        if !at_least(&version, MIN_VERSION) {
            let reason = HarnessReason::TooOld { needs: MIN_VERSION.to_owned() };
            let detail = format!("unavailable: needs {MIN_VERSION}");
            return unavailable(Some(version), reason, detail);
        }
        let home = text(&tool_home(host));
        let signed_in = run_probe_cmd(
            &program,
            &["login", "--status"],
            &[("HOME", home.as_str()), (FILE_TOKEN_VAR, "1"), (DISABLE_UPDATE_VAR, "true")],
        )
        .is_some_and(|(ok, _)| ok);
        if !signed_in {
            return unavailable(
                Some(version),
                HarnessReason::SignInUnverified,
                format!(
                    "not signed in, or the sign-in could not be verified (the check needs the \
                     network): {LOGIN_HINT}"
                ),
            );
        }
        Probe { available: true, version: Some(version), detail: text(&program), reason: None }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::InboxFile, resume: true, usage: true, needs_network: true }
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
        let home = tool_home(host);
        let guest_home = Path::new(SANDBOX_HOME);
        for sub in STATE_SUBDIRS {
            mounts.push(Mount {
                host: home.join(sub),
                guest: guest_home.join(sub),
                access: Access::ReadWrite,
            });
        }
        SandboxNeeds {
            mounts,
            env: vec![
                (FILE_TOKEN_VAR.to_owned(), "1".to_owned()),
                (DISABLE_UPDATE_VAR.to_owned(), "true".to_owned()),
            ],
            network: true,
        }
    }

    fn run_needs(&self, run: &RunContext, host: &HostEnv) -> Result<SandboxNeeds, HarnessError> {
        let home = tool_home(host);
        for sub in STATE_SUBDIRS {
            make_dir(&home.join(sub))?;
        }
        let harness_dir = run.run_dir.join("harness");
        let plugin_dir = harness_dir.join(".agents/plugins").join(PLUGIN_NAME);
        write_file(&plugin_dir.join("plugin.json"), plugin_json(PLUGIN_NAME).as_bytes(), 0o644)?;
        write_file(&plugin_dir.join("hooks.json"), steer_hooks_json().as_bytes(), 0o644)?;
        let bash_env = bash_env_file(run);
        write_file(&bash_env, BASH_ENV_BODY.as_bytes(), 0o644)?;
        write_file(&prompt_file(run), prompt_text(run, host).as_bytes(), 0o644)?;

        let mut needs = self.sandbox_needs(host);
        needs.mounts.push(Mount {
            host: harness_dir.clone(),
            guest: harness_dir,
            access: Access::ReadOnly,
        });
        let mut env = Vec::new();
        if run.sandboxed {
            env.push((FILE_TOKEN_VAR.to_owned(), "1".to_owned()));
        }
        env.push((DISABLE_UPDATE_VAR.to_owned(), "true".to_owned()));
        env.push((BASH_ENV_VAR.to_owned(), text(&bash_env)));
        needs.env = env;
        Ok(needs)
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Ok(())
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        let on_host = installed(host)?;
        let program = if run.sandboxed { PathBuf::from(GUEST_PROGRAM) } else { on_host };
        let whole = prompt_text(run, host);
        let arg_text = if whole.len() <= ARG_MAX { whole } else { short_prompt_text(run) };
        let mut args = vec![
            "-p".to_owned(),
            arg_text,
            "--output-format".to_owned(),
            "stream-json".to_owned(),
            "--disable-slash-commands".to_owned(),
            "--add-dir".to_owned(),
            text(&run.run_dir.join("harness")),
        ];
        for (flag, value) in [("--model", &run.role.model), ("--effort", &run.role.effort)] {
            if let Some(value) = value {
                args.extend([flag.to_owned(), value.clone()]);
            }
        }
        if let Some(session) = resumed_session(run, host) {
            args.extend(["--conversation".to_owned(), session.to_owned()]);
        }
        if run.sandboxed {
            args.push("--dangerously-skip-permissions".to_owned());
        }
        Ok(CommandSpec { program, args, env: Vec::new(), stdin: Vec::new() })
    }

    fn encode_message(&self, _text: &str) -> Vec<u8> {
        Vec::new()
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        if !state.scratch.is_object() {
            state.scratch = json!({});
        }
        match line["event"].as_str() {
            Some("init") if state.session.is_none() => {
                let Some(session) = line["conversation_id"].as_str().filter(|s| !s.is_empty())
                else {
                    return Vec::new();
                };
                state.session = Some(session.to_owned());
                vec![SessionEvent::Started { session: session.to_owned() }]
            }
            Some("step_update") => parse_step_update(&line["step_update"], state),
            Some("result") => parse_result(&line["result"], state),
            _ => Vec::new(),
        }
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        match &state.last_error {
            Some(SessionError::Auth(detail)) => SessionEnd::AuthFailed { detail: detail.clone() },
            Some(SessionError::Limit(detail)) => {
                SessionEnd::UsageLimit { reset_at: state.limit_reset_at, detail: detail.clone() }
            }
            _ if let Some(tool) = state.scratch["refused"].as_str() => {
                SessionEnd::Blocked { tool: tool.to_owned(), reason: NOBODY_TO_ASK.to_owned() }
            }
            _ if let Some(reason) = state.scratch["gone"].as_str() => {
                SessionEnd::Blocked { tool: "session".to_owned(), reason: reason.to_owned() }
            }
            Some(SessionError::Api(detail)) => SessionEnd::ApiError { detail: detail.clone() },
            None if exit.signal.is_none() && exit.code == Some(0) && state.turns > 0 => {
                SessionEnd::Completed
            }
            None => SessionEnd::Crashed {
                detail: format!("agy ended early (exit {:?}, signal {:?})", exit.code, exit.signal),
            },
        }
    }

    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        let program = installed(host)?;
        let lead_dir = lead.home.join("lead/agy");
        let plugin_dir = lead_dir.join(".agents/plugins").join(LEAD_PLUGIN_NAME);
        let files = vec![
            (plugin_dir.join("plugin.json"), plugin_json(LEAD_PLUGIN_NAME)),
            (plugin_dir.join("hooks.json"), lead_hooks_json(&lead.hook_command)),
        ];
        let mut args = vec!["-i".to_owned(), lead.prompt.clone()];
        if let Some(session) = &lead.resume {
            args.extend(["--conversation".to_owned(), session.clone()]);
        }
        args.extend(["--add-dir".to_owned(), text(&lead_dir)]);
        Ok(LeadSpec { program, args, env: lead.env.clone(), files, resumed: lead.resume.is_some() })
    }

    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        let program = program(host)?;
        let home = tool_home(host);
        make_dir(&home).ok()?;
        Some(CommandSpec {
            program,
            args: vec!["login".to_owned(), "--no-browser".to_owned()],
            env: vec![
                ("HOME".to_owned(), text(&home)),
                (FILE_TOKEN_VAR.to_owned(), "1".to_owned()),
                (DISABLE_UPDATE_VAR.to_owned(), "true".to_owned()),
            ],
            stdin: Vec::new(),
        })
    }

    fn quota(&self, host: &HostEnv, _now: Timestamp) -> Vec<QuotaReading> {
        let Some(program) = program(host) else {
            return Vec::new();
        };
        let home = text(&tool_home(host));
        let Some((ok, out)) = run_probe_cmd(
            &program,
            &["usage", "--json"],
            &[("HOME", home.as_str()), (FILE_TOKEN_VAR, "1"), (DISABLE_UPDATE_VAR, "true")],
        ) else {
            return Vec::new();
        };
        if !ok {
            return Vec::new();
        }
        parse_quota(&out)
    }
}
