//! The Hermes adapter (plan of I3 §10.3, measures Q3 and X2).
//!
//! Hermes's one-shot command is a client of a gateway, and the gateway is where the model is called and
//! the tools run. Each card gets a home of its own, the client finds no gateway there and starts one
//! **inside the sandbox**, whose end takes it. The command is the interpreter of the dependency
//! environment the installation committed, with Hermes's own bootstrap — never the launcher script, which
//! may repair or install.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wzdr_core::model::{CardId, Usage};
use wzdr_core::transcript::{Action, Step};
use wzdr_sandbox::{Access, Mount, SandboxNeeds};

use crate::steer::{HEADER, INBOX_VAR};
use crate::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, LeadSpec,
    ParseState, Probe, RunContext, SessionEnd, SessionError, SessionEvent, Steer,
};
use wzdr_core::ports::HarnessReason;

/// The lowest version measured (GC30).
pub const MIN_VERSION: &str = "0.23.6";
/// The adapter's state folder under `WZDR_HOME`.
pub const STATE_DIR: &str = "harness/hermes";

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const LOGIN_HINT: &str = "run `wzdr harness login hermes`";
const SHELL: &str = "/bin/sh";
/// Hermes's variable for the prompt of one session.
const PROMPT_VAR: &str = "HERMES_EPHEMERAL_SYSTEM_PROMPT";
/// What the lead's session may read when its prompt did not arrive by the variable.
const LEAD_PROMPT: &str = "lead/PROMPT.md";
/// The files of the tool's home a card's home is made of: the configuration, and where a key is.
const COPIED: [&str; 3] = ["config.yaml", ".env", "auth.json"];
/// Where the sums of what was copied are kept: beside the card's home, never in it.
const SUMS: &str = "sums.json";
/// Where the login says which settings it set: beside the tool's home.
const SETTINGS_SUM: &str = "settings.sum";

const PLUGIN_NAME: &str = "wzdr-steer";
const PLUGIN_INIT: &str = include_str!("../plugins/hermes/__init__.py");
const PLUGIN_MANIFEST: &str = include_str!("../plugins/hermes/plugin.yaml");

/// The discard, its output sent to standard error, then the resume, whatever the discard answered. The
/// id, the file and Hermes's own words are the shell's arguments, never written into this line.
const RESUME_LINE: &str = "id=$1 q=$2; shift 2; \"$@\" sessions discard \"$id\" --yes >&2; exec \"$@\" chat --resume \"$id\" --query-file \"$q\" --format stream-json --source tool";

/// The eight settings a run needs, by Hermes's own `config set` (plan §10.3, « The login »): key, then
/// the value as the shell's line holds it — a list is one quoted word of JSON.
fn settings() -> [(&'static str, String); 8] {
    [
        ("terminal.backend", "local".to_owned()),
        ("memory.memory_enabled", "false".to_owned()),
        ("memory.user_profile_enabled", "false".to_owned()),
        ("agent.disabled_toolsets", "'[\"skills\", \"memory\"]'".to_owned()),
        ("terminal.client_env_passthrough", format!("'[\"{INBOX_VAR}\"]'")),
        ("plugins.enabled", format!("'[\"{PLUGIN_NAME}\"]'")),
        ("security.protected_instruction_files", "false".to_owned()),
        ("auxiliary.title_generation.enabled", "false".to_owned()),
    ]
}

/// The sum of this version's settings, keys and values: what the login writes and the probe compares.
fn settings_sum() -> String {
    let lines: String = settings().iter().map(|(key, value)| format!("{key} {value}\n")).collect();
    sum(lines.as_bytes())
}

/// Adapter of `hermes`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Hermes;

/// What the installation gives a run: Hermes's own words, and the three folders it reads.
#[derive(Debug, Clone)]
struct Install {
    /// The interpreter of the committed environment.
    interpreter: PathBuf,
    /// Hermes's own bootstrap, the text its runtime command prints after `-c`.
    bootstrap: String,
    /// The three folders of the installation, never the folder that holds them.
    folders: [PathBuf; 3],
}

impl Install {
    /// `-I -c <bootstrap>`: what follows the interpreter.
    fn words(&self) -> Vec<String> {
        ["-I", "-c"].map(str::to_owned).into_iter().chain([self.bootstrap.clone()]).collect()
    }
}

/// The tool's own home of Hermes, where `wzdr harness login hermes` is run.
fn tool_home(host: &HostEnv) -> PathBuf {
    host.home.join(STATE_DIR).join("home")
}

/// The folder for the install's locks, beside the tool's home.
fn tool_istate(host: &HostEnv) -> PathBuf {
    host.home.join(STATE_DIR).join("istate")
}

/// What Hermes keeps for a card: `<home>/harness/hermes/cards/card-<id>`. Its `home` is `HERMES_HOME`.
pub fn card_home(host: &HostEnv, card: CardId) -> PathBuf {
    host.home.join(STATE_DIR).join("cards").join(format!("card-{card}"))
}

/// The program: the override (a path, or a name looked up), else `hermes` in `host.path`.
fn program(host: &HostEnv) -> Option<PathBuf> {
    let name = host.program_override.as_deref().unwrap_or("hermes");
    if name.contains('/') {
        let path = PathBuf::from(name);
        return path.is_file().then_some(path);
    }
    host.path.iter().map(|dir| dir.join(name)).find(|path| path.is_file())
}

/// What the program prints for `args`, bounded: a program that hangs must not hold the caller.
fn printed(program: &Path, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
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
    status.success().then_some(out)
}

/// The version in the words of `--version` (« Hermes Agent v0.23.6 (…) … »): the first word that is
/// one, its `v` taken off.
fn version(program: &Path) -> Option<String> {
    let out = printed(program, &["--version"])?;
    out.split_whitespace().find_map(|word| {
        let number = word.strip_prefix('v').unwrap_or(word);
        let whole = number.split('.').count() >= 2
            && number
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
        whole.then(|| number.to_owned())
    })
}

/// `a.b.c` as numbers; a part that is no number is zero.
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

/// The bootstrap, and the folder of Hermes's code it puts first in the interpreter's path, from the
/// runtime command: one JSON line, `[interpreter, "-I", "-c", bootstrap]`.
fn runtime_command(program: &Path) -> Result<(String, PathBuf), String> {
    const NONE: &str = "`hermes --print-runtime-command` gave no runtime command";
    let out = printed(program, &["--print-runtime-command"]).ok_or(NONE)?;
    let words: Vec<String> = out
        .lines()
        .find_map(|line| serde_json::from_str::<Vec<String>>(line.trim()).ok())
        .ok_or(NONE)?;
    let at = words.iter().position(|word| word == "-c").ok_or(NONE)?;
    let bootstrap = words.get(at + 1).ok_or(NONE)?.clone();
    const MARK: &str = "sys.path.insert(0, '";
    let start = bootstrap.find(MARK).ok_or(NONE)? + MARK.len();
    let length = bootstrap[start..].find('\'').ok_or(NONE)?;
    let code = PathBuf::from(&bootstrap[start..start + length]);
    Ok((bootstrap, code))
}

/// The interpreter of the environment the installation committed: of the keys under `installs`, the
/// first (by name) whose `facts.json` names an environment that exists and lies there. An installation
/// may hold a key committed on another machine.
fn committed_interpreter(installs: &Path) -> Option<PathBuf> {
    let under = fs::canonicalize(installs).unwrap_or_else(|_| installs.to_path_buf());
    let mut keys: Vec<PathBuf> = fs::read_dir(installs).ok()?.flatten().map(|e| e.path()).collect();
    keys.sort();
    keys.into_iter().find_map(|key| {
        let facts: Value = serde_json::from_slice(&fs::read(key.join("facts.json")).ok()?).ok()?;
        let environment = PathBuf::from(facts["packages"]["venv"]["environment"].as_str()?);
        let interpreter = environment.join("bin/python");
        let lies_there = fs::canonicalize(&environment)
            .is_ok_and(|real| real.starts_with(&under) || real.starts_with(installs));
        (interpreter.is_file() && lies_there).then_some(interpreter)
    })
}

/// Everything the installation gives, or the sentence that says what is missing.
fn install(host: &HostEnv) -> Result<Install, String> {
    let program = program(host).ok_or("hermes is not installed: no `hermes` program found")?;
    let (bootstrap, code) = runtime_command(&program)?;
    let root =
        code.parent().ok_or("`hermes --print-runtime-command` names no folder of the code")?;
    let installs = root.join("installs");
    let interpreter = committed_interpreter(&installs).ok_or(
        "no committed environment: no `installs/<key>/facts.json` of Hermes names a dependency \
         environment that exists here (run `hermes pm repair`)",
    )?;
    let tools = root.join("tools");
    Ok(Install { interpreter, bootstrap, folders: [code, installs, tools] })
}

/// A tool's home that is logged in: a configuration, and a credential file beside it, by presence.
fn logged_in(host: &HostEnv) -> bool {
    let home = tool_home(host);
    home.join("config.yaml").is_file()
        && [".env", "auth.json"].iter().any(|f| home.join(f).is_file())
}

/// The step of the login line that opens Hermes's own `model` screen, where it asks for a
/// provider's key.
const MODEL_SCREEN: &str = " && \"$@\" model";

/// Whether `login`, as this adapter built it, opens that screen: the key given there is one the
/// agents' sandbox will hold, and the caller says so.
pub fn asks_provider_key(login: &CommandSpec) -> bool {
    login.args.iter().any(|arg| arg.contains(MODEL_SCREEN))
}

fn settings_sum_file(host: &HostEnv) -> PathBuf {
    host.home.join(STATE_DIR).join(SETTINGS_SUM)
}

/// Whether a login of the tool set this version's settings on its home. Hermes's own file is not read
/// back: a setting changed by hand afterwards is not seen.
fn settings_set(host: &HostEnv) -> bool {
    fs::read_to_string(settings_sum_file(host)).is_ok_and(|text| text.trim_end() == settings_sum())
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
    // A file that already existed keeps the mode it had: say it.
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| io_error("cannot write", path, &e))
}

/// A sum of a file's bytes, to see that it changed: FNV-1a over the bytes, and the length. Not a
/// secret's protection — the sums sit beside the files they describe.
fn sum(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}-{}", bytes.len())
}

/// The card's home follows the tool's: a file whose sum is no longer the one recorded at its last copy
/// is copied again; one that did not move is left as the card's own sessions made it.
fn follow_tool_home(tool: &Path, card: &Path, state: &Path) -> Result<(), HarnessError> {
    let recorded_at = state.join(SUMS);
    let mut recorded: BTreeMap<String, String> = fs::read(&recorded_at)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut moved = false;
    for name in COPIED {
        let Ok(bytes) = fs::read(tool.join(name)) else { continue };
        let now = sum(&bytes);
        let there = card.join(name).is_file();
        if there && recorded.get(name) == Some(&now) {
            continue;
        }
        write_file(&card.join(name), &bytes, 0o600)?;
        recorded.insert(name.to_owned(), now);
        moved = true;
    }
    if moved {
        let text = serde_json::to_vec(&recorded).unwrap_or_default();
        write_file(&recorded_at, &text, 0o600)?;
    }
    Ok(())
}

/// The prompt's file: the role's own prompt, a blank line, the message — the message alone for a
/// resumed process, whose session already holds the prompt.
fn prompt_text(run: &RunContext) -> String {
    if run.resume.is_some() || run.role.prompt.trim().is_empty() {
        run.first_message.clone()
    } else {
        format!("{}\n\n{}", run.role.prompt, run.first_message)
    }
}

fn prompt_file(run: &RunContext) -> PathBuf {
    run.run_dir.join("harness/prompt.md")
}

fn read_only(path: &Path) -> Mount {
    Mount { host: path.to_path_buf(), guest: path.to_path_buf(), access: Access::ReadOnly }
}

fn read_write(path: &Path) -> Mount {
    Mount { host: path.to_path_buf(), guest: path.to_path_buf(), access: Access::ReadWrite }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// What Hermes's own `result` line says of a failure, by its head (GC29): never a word of the
/// agent's text.
fn classify(error: &str) -> SessionError {
    let status = error.strip_prefix("HTTP ").map(|rest| rest.split(':').next().unwrap_or(rest));
    match status.map(str::trim) {
        Some("401" | "403") => SessionError::Auth(error.to_owned()),
        Some("429") => SessionError::Limit(error.to_owned()),
        _ => SessionError::Api(error.to_owned()),
    }
}

/// The head of Hermes's refusal of a session whose folder is gone (0.23.6, exit 1, no call of the
/// model).
const FOLDER_GONE: &str = "⚠️ This chat's working folder no longer exists";

/// The id in a line `Session: <id>` of Hermes's standard error, its first line, written when the
/// session is made — before the first tool call, before any line of standard output (the plan of
/// I3's measure of the adapter, X2). The line after it, `session_id: <id>`, is not one.
pub fn session_of_error(line: &str) -> Option<String> {
    let id = line.trim_end().strip_prefix("Session: ")?;
    (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| id.to_owned())
}

/// What the `result` line ends a turn with: Hermes's exit for a turn that waits for a human.
const WAITS: i64 = 3;

/// What names a call and its answer: its id, or the tool's name when Hermes gives none.
fn call(line: &Value) -> String {
    let id = line["tool_call_id"].as_str().or_else(|| line["name"].as_str());
    id.unwrap_or_default().to_owned()
}

/// What a tool of Hermes is called for.
fn action(tool: &str, input: &Value) -> Action {
    let word = |key: &str| input[key].as_str().map(str::to_owned);
    let known = match tool {
        "terminal" => word("command").map(|command| Action::runs(&command, None)),
        "read_file" => word("path").map(|path| Action::Reads { path }),
        "write_file" => word("path").map(|path| Action::Edits { path }),
        // A patch names its file, or its files in its own text.
        "patch" => word("path")
            .or_else(|| patched(input["patch"].as_str()?))
            .map(|path| Action::Edits { path }),
        "search_files" => word("pattern").map(|pattern| Action::Searches { pattern }),
        "web_search" => word("query").map(|what| Action::Browses { what }),
        "web_extract" => {
            input["urls"][0].as_str().map(|what| Action::Browses { what: what.into() })
        }
        _ => None,
    };
    known.unwrap_or_else(|| Action::Uses { tool: tool.to_owned() })
}

/// The first file of a patch in the `*** Begin Patch` form.
fn patched(patch: &str) -> Option<String> {
    let heads = ["*** Update File: ", "*** Add File: ", "*** Delete File: "];
    patch
        .lines()
        .find_map(|line| heads.iter().find_map(|head| line.strip_prefix(head)))
        .map(|path| path.trim().to_owned())
}

/// The text a tool's answer holds, and whether it went through. Hermes's tools answer with an object
/// in JSON, which Hermes cuts at 5 000 characters: what is left of it is read all the same.
fn answer(raw: &str) -> (String, bool) {
    let cut = raw.strip_suffix("...").unwrap_or(raw);
    let object = serde_json::from_str::<Value>(raw).ok().or_else(|| {
        // Cut inside a string: closed there, after the escape the cut may have halved.
        (0..=6)
            .filter_map(|back| cut.get(..cut.len().checked_sub(back)?))
            .find_map(|head| serde_json::from_str(&format!("{head}\"}}")).ok())
    });
    let Some(object) = object.filter(Value::is_object) else { return (raw.to_owned(), true) };
    let text = |key: &str| object[key].as_str().filter(|text| !text.is_empty());
    let output = ["output", "content", "diff"].iter().find_map(|key| text(key));
    let ok = object["exit_code"].as_i64().unwrap_or(0) == 0
        && object["success"] != false
        && text("error").is_none();
    let told = match (output, text("error")) {
        (Some(output), Some(error)) => format!("{output}\n{error}"),
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        // A command that printed nothing has nothing to tell; another object is told as it is.
        (None, None) if object["output"].is_string() => String::new(),
        (None, None) => raw.to_owned(),
    };
    (told, ok)
}

fn result(line: &Value, state: &mut ParseState) -> Vec<SessionEvent> {
    if !state.scratch.is_object() {
        state.scratch = json!({});
    }
    let count = |name: &str| line["tokens"][name].as_u64().unwrap_or(0);
    let cached = count("cache_read").saturating_add(count("cache_write"));
    // Hermes counts a session behind its gateway with the cache inside the input, and any other one
    // with the cache beside it; the total says which. The board's counts never hold each other.
    let inside = count("total") == count("input").saturating_add(count("output"));
    let input = count("input").saturating_sub(if inside { cached } else { 0 });
    let mut events = Vec::new();
    // The line holds the whole reply again: it is told here only when no piece of it was.
    let reply = line["text"].as_str().unwrap_or_default().trim();
    if state.scratch["said"] != true && !reply.is_empty() {
        events.push(SessionEvent::Step(Step::Says { text: reply.to_owned(), more: false }));
    }
    state.scratch["said"] = Value::Null;
    state.scratch["saying"] = Value::Null;
    if let Some(session) = line["session_id"].as_str().filter(|id| !id.is_empty()) {
        state.session = Some(session.to_owned());
        events.push(SessionEvent::Started { session: session.to_owned() });
    }
    state.turns = state.turns.saturating_add(1);
    state.usage = Usage {
        input_tokens: input,
        output_tokens: count("output"),
        cache_read_tokens: count("cache_read"),
        cache_write_tokens: count("cache_write"),
        // Hermes reports none it can vouch for.
        cost_usd: None,
    };
    events.push(SessionEvent::Usage(state.usage.clone()));
    let error = line["error"].as_str().filter(|text| !text.is_empty());
    let waits = line["exit_code"].as_i64() == Some(WAITS);
    state.scratch["error"] = error.map_or(Value::Null, |text| Value::String(text.to_owned()));
    match error {
        // A turn that waits for a human is the card's trouble, read by `end` from the exit.
        Some(_) if waits => state.last_error = None,
        Some(text) => {
            let failure = classify(text);
            state.last_error = Some(failure.clone());
            events.push(SessionEvent::Error(failure));
        }
        None => state.last_error = None,
    }
    let ok = line["exit_code"].as_i64() == Some(0) && error.is_none();
    events.push(SessionEvent::TurnEnded { ok });
    events
}

impl Harness for Hermes {
    fn id(&self) -> &'static str {
        "hermes"
    }

    fn probe(&self, host: &HostEnv) -> Probe {
        let unavailable =
            |version, reason, detail: String| Probe { available: false, version, detail, reason };
        let Some(program) = program(host) else {
            let detail = "hermes is not installed: no `hermes` program found".into();
            return unavailable(None, Some(HarnessReason::NotInstalled), detail);
        };
        let Some(version) = version(&program) else {
            let detail = "`hermes --version` gave no version".into();
            return unavailable(None, Some(HarnessReason::NoVersion), detail);
        };
        if !at_least(&version, MIN_VERSION) {
            let reason = HarnessReason::TooOld { needs: MIN_VERSION.to_owned() };
            let detail = format!("unavailable: needs {MIN_VERSION}");
            return unavailable(Some(version), Some(reason), detail);
        }
        if let Err(sentence) = install(host) {
            return unavailable(Some(version), None, sentence);
        }
        if !logged_in(host) {
            let detail =
                format!("the tool's home of Hermes has no model and no credential: {LOGIN_HINT}");
            return unavailable(Some(version), Some(HarnessReason::NotSignedIn), detail);
        }
        if !settings_set(host) {
            let detail =
                format!("the tool's home of Hermes lacks the settings a run needs: {LOGIN_HINT}");
            return unavailable(Some(version), Some(HarnessReason::NotConfigured), detail);
        }
        Probe { available: true, version: Some(version), detail: text(&program), reason: None }
    }

    fn capabilities(&self) -> Capabilities {
        // Each as seen on 0.23.6, in the sandbox (GC28): the plug-in delivers (X2, point 3), a
        // headless resume works (Q3), the `result` line counts tokens.
        Capabilities { steer: Steer::InboxFile, resume: true, usage: true, needs_network: true }
    }

    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds {
        let mounts = install(host)
            .map(|install| {
                install.folders.iter().filter(|p| p.exists()).map(|p| read_only(p)).collect()
            })
            .unwrap_or_default();
        SandboxNeeds { mounts, env: Vec::new(), network: true }
    }

    fn run_needs(&self, run: &RunContext, host: &HostEnv) -> Result<SandboxNeeds, HarnessError> {
        let install = install(host).map_err(HarnessError::NotInstalled)?;
        let state = card_home(host, run.card);
        let (home, istate) = (state.join("home"), state.join("istate"));
        make_dir(&home)?;
        make_dir(&istate)?;
        follow_tool_home(&tool_home(host), &home, &state)?;
        let plugin = home.join("plugins").join(PLUGIN_NAME);
        write_file(&plugin.join("plugin.yaml"), PLUGIN_MANIFEST.as_bytes(), 0o644)?;
        write_file(&plugin.join("__init__.py"), PLUGIN_INIT.as_bytes(), 0o644)?;
        write_file(&prompt_file(run), prompt_text(run).as_bytes(), 0o644)?;

        let mut mounts: Vec<Mount> =
            install.folders.iter().filter(|path| path.exists()).map(|p| read_only(p)).collect();
        mounts.push(read_only(&run.run_dir.join("harness")));
        mounts.extend([read_write(&home), read_write(&istate)]);
        let mut env = vec![
            ("HERMES_HOME".to_owned(), text(&home)),
            ("HERMES_INSTALL_STATE_DIR".to_owned(), text(&istate)),
            ("HERMES_DISABLE_LAZY_INSTALLS".to_owned(), "1".to_owned()),
        ];
        if !run.sandboxed {
            // Without a sandbox the gateway writes two lock files in the user's own state folder of
            // Hermes unless one variable names another place (X2, point 7).
            let locks = state.join("locks");
            make_dir(&locks)?;
            env.push(("HERMES_GATEWAY_LOCK_DIR".to_owned(), text(&locks)));
        }
        Ok(SandboxNeeds { mounts, env, network: true })
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Ok(())
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        let install = install(host).map_err(HarnessError::NotInstalled)?;
        if !logged_in(host) {
            return Err(HarnessError::NotLoggedIn(LOGIN_HINT.to_owned()));
        }
        let query = text(&prompt_file(run));
        let interpreter = text(&install.interpreter);
        let (program, args) = match &run.resume {
            // A session whose turn was cut is paused until it is discarded, and a discard changes
            // nothing of a sound one: always discard, in the same sandbox, then resume. Neither
            // `--yolo` nor `-m`: Hermes refuses, on a session that exists, what differs from its launch.
            Some(session) => {
                let mut args: Vec<String> =
                    ["-c", RESUME_LINE, "sh", session.as_str(), query.as_str()]
                        .map(str::to_owned)
                        .into();
                args.push(interpreter);
                args.extend(install.words());
                (PathBuf::from(SHELL), args)
            }
            None => {
                let mut args = install.words();
                args.extend(
                    [
                        "chat",
                        "--query-file",
                        query.as_str(),
                        "--format",
                        "stream-json",
                        "--source",
                        "tool",
                        "--yolo",
                    ]
                    .map(str::to_owned),
                );
                if let Some(model) = &run.role.model {
                    args.extend(["-m".to_owned(), model.clone()]);
                }
                (install.interpreter.clone(), args)
            }
        };
        Ok(CommandSpec { program, args, env: Vec::new(), stdin: Vec::new() })
    }

    fn encode_message(&self, text: &str) -> Vec<u8> {
        // Not told on an input: the engine appends to the inbox with `steer::append`.
        let mut bytes = json!({ "text": text }).to_string().into_bytes();
        bytes.push(b'\n');
        bytes
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match line["type"].as_str() {
            Some("text") => {
                let Some(text) = line["text"].as_str() else { return Vec::new() };
                if !state.scratch.is_object() {
                    state.scratch = json!({});
                }
                // The words come by pieces, until a tool is called.
                let more = state.scratch["saying"] == true;
                state.scratch["saying"] = Value::Bool(true);
                state.scratch["said"] = Value::Bool(true);
                vec![SessionEvent::Step(Step::Says { text: text.to_owned(), more })]
            }
            Some("tool_use") => {
                if state.scratch.is_object() {
                    state.scratch["saying"] = Value::Null;
                }
                let name = line["name"].as_str().unwrap_or("tool");
                vec![SessionEvent::Step(Step::Does {
                    id: call(&line),
                    action: action(name, &line["input"]),
                })]
            }
            Some("tool_result") => {
                let raw = line["output"].as_str().unwrap_or_default();
                // The board's messages ride on it, behind the tool's own answer.
                let heard = raw.find(HEADER).unwrap_or(raw.len());
                let (mut output, ok) = answer(raw[..heard].trim_end());
                let ok = ok && line["is_error"] != true;
                // What is left of an object is counts, which say nothing of a file written.
                let wrote = ok && matches!(line["name"].as_str(), Some("write_file" | "patch"));
                if wrote && output.starts_with('{') {
                    output.clear();
                }
                if heard < raw.len() {
                    output.push_str("\n\n");
                    output.push_str(&raw[heard..]);
                }
                vec![SessionEvent::Step(Step::Answers { id: call(&line), output, ok })]
            }
            Some("result") => result(&line, state),
            // `init`: nothing.
            _ => Vec::new(),
        }
    }

    fn parse_stderr(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        // The id, from the start, so a first turn that is cut still leaves the board the session.
        session_of_error(line).map_or(Vec::new(), |session| {
            state.session = Some(session.clone());
            vec![SessionEvent::Started { session }]
        })
    }

    fn chatter(&self, line: &str) -> bool {
        ["Session: ", "session_id: ", "Nothing to discard: "].iter().any(|h| line.starts_with(h))
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        let by_exit = exit.signal.is_none() && exit.code == Some(WAITS as i32);
        match &state.last_error {
            Some(SessionError::Auth(detail)) => SessionEnd::AuthFailed { detail: detail.clone() },
            // No reset instant: none is in a field of the line (X2, point 4).
            Some(SessionError::Limit(detail)) => {
                SessionEnd::UsageLimit { reset_at: None, detail: detail.clone() }
            }
            // A human awaited, or a paused session that the discard did not heal: both the card's.
            _ if by_exit => {
                let reason = state.scratch["error"]
                    .as_str()
                    .unwrap_or("Hermes ended the turn on a question to a human")
                    .to_owned();
                let tool = if reason.starts_with("Input required") { "input" } else { "session" };
                SessionEnd::Blocked { tool: tool.to_owned(), reason }
            }
            // Nothing of the harness is at fault: its failures in a row would suspend it for every card.
            Some(SessionError::Api(detail)) if detail.starts_with(FOLDER_GONE) => {
                SessionEnd::Blocked { tool: "session".to_owned(), reason: detail.clone() }
            }
            Some(SessionError::Api(detail)) => SessionEnd::ApiError { detail: detail.clone() },
            None if exit.signal.is_none() && exit.code == Some(0) && state.turns > 0 => {
                SessionEnd::Completed
            }
            None => SessionEnd::Crashed {
                detail: format!(
                    "hermes ended early (exit {:?}, signal {:?})",
                    exit.code, exit.signal
                ),
            },
        }
    }

    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        let program = program(host).ok_or_else(|| {
            HarnessError::NotInstalled("hermes is not installed: no `hermes` program found".into())
        })?;
        let mut args = Vec::new();
        if let Some(session) = &lead.resume {
            args.extend(["--resume".to_owned(), session.clone()]);
        }
        // The user's own Hermes, on the user's own home: no variable names another one.
        let mut env = lead.env.clone();
        env.push((PROMPT_VAR.to_owned(), lead.prompt.clone()));
        Ok(LeadSpec {
            program,
            args,
            env,
            files: vec![(lead.home.join(LEAD_PROMPT), lead.prompt.clone())],
            resumed: lead.resume.is_some(),
        })
    }

    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        let install = install(host).ok()?;
        // Hermes's own screen needs a terminal: only a home with no provider chosen is shown it. Then
        // the settings: the first command that fails ends the line with its exit code. The sum of what
        // was set is removed first and written last, so it never speaks for a login that failed. No
        // value is the user's — the line holds no secret, and the file is the shell's argument.
        let mut line = String::from("f=$1 s=$2; shift 2; rm -f -- \"$f\"");
        if !logged_in(host) {
            line.push_str(MODEL_SCREEN);
        }
        for (key, value) in settings() {
            line.push_str(&format!(" && \"$@\" config set {key} {value}"));
        }
        line.push_str(" && printf '%s\\n' \"$s\" > \"$f\"");
        let mut args = vec!["-c".to_owned(), line, "sh".to_owned()];
        args.extend([text(&settings_sum_file(host)), settings_sum()]);
        args.push(text(&install.interpreter));
        args.extend(install.words());
        Some(CommandSpec {
            program: PathBuf::from(SHELL),
            args,
            env: vec![
                ("HERMES_HOME".to_owned(), text(&tool_home(host))),
                ("HERMES_INSTALL_STATE_DIR".to_owned(), text(&tool_istate(host))),
                ("HERMES_DISABLE_LAZY_INSTALLS".to_owned(), "1".to_owned()),
            ],
            stdin: Vec::new(),
        })
    }

    fn card_state(&self, card: CardId, host: &HostEnv) -> Option<PathBuf> {
        Some(card_home(host, card))
    }
}
