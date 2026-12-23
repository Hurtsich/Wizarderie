//! `wzdr serve` and `wzdr stop`: the store, the engine and the server wired together, one process
//! for one home.
//!
//! The process holds `<home>/serve.lock` for its whole life: that, and not the pid of `server.json`,
//! says whether a server runs. A file left by a server that was killed names a pid that is nobody's,
//! or somebody else's, and is never signalled.

use crate::text::{french, pick, tr};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::Args;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::signal::unix::{SignalKind, signal};
use wzdr_core::config::Config;
use wzdr_core::error::Error;
use wzdr_core::model::Timestamp;
use wzdr_engine::{Engine, EngineConfig, HANDOVER_GRACE_MS};
use wzdr_server::{AppState, LeadWatch};
use wzdr_store::Store;

use crate::client::CliError;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The longest wait between two ticks of the dispatcher (plan §5).
const TICK_MS: u64 = 30_000;
/// What a detached server is given to answer its health check.
const START_WAIT: Duration = Duration::from_secs(10);
/// What a server is given to end its runs and leave.
const STOP_WAIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(50);
/// Written by `wzdr stop`, lifted by every start of a server: the desktop shell does not restart a server
/// while it stands (decision `2026-12-11-stop-with-the-window-open`).
pub(crate) const STOPPED_MARKER: &str = "stopped";

#[derive(Args)]
pub struct ServeArgs {
    /// Port on 127.0.0.1 (default: the one of `config.toml`; 0: any free one)
    #[arg(long)]
    pub port: Option<u16>,
    /// Leave the terminal and return once the server answers
    #[arg(long)]
    pub detach: bool,
}

/// What `<home>/server.json` says of the server that runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ServerInfo {
    pub pid: u32,
    pub port: u16,
    pub started_at: Timestamp,
    pub version: String,
}

/// `WZDR_HOME`, else the platform's data folder.
pub fn home() -> PathBuf {
    let set = std::env::var_os("WZDR_HOME").filter(|value| !value.is_empty());
    let home = match set {
        Some(path) => PathBuf::from(path),
        None => dirs::data_dir().unwrap_or_else(|| PathBuf::from(".local/share")).join("wzdr"),
    };
    std::path::absolute(&home).unwrap_or(home)
}

/// `wzdr …` as the user must type it: with its home in front when that is not the default one — a
/// command copied from the assistant must reach the same server.
pub(crate) fn command(text: &str) -> String {
    if home_is_default() {
        return text.to_owned();
    }
    format!("WZDR_HOME={} {text}", shell_word(&home().to_string_lossy()))
}

/// Whether the commands of this shell reach the default home: no `WZDR_HOME`, or one that names it.
pub(crate) fn home_is_default() -> bool {
    if std::env::var_os("WZDR_HOME").is_none_or(|value| value.is_empty()) {
        return true;
    }
    dirs::data_dir().map(|dir| dir.join("wzdr")).is_some_and(|dir| dir == home())
}

/// A word for a shell: bare when it has only safe characters, else in single quotes.
pub(crate) fn shell_word(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "/._-+@:,=~".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

pub(crate) fn server_info() -> Option<ServerInfo> {
    let text = fs::read(home().join("server.json")).ok()?;
    serde_json::from_slice(&text).ok()
}

/// What the machine refused: said, with the path, as a refusal.
fn io(what: &str, path: &Path, error: std::io::Error) -> CliError {
    CliError::refused(tr!(
        "cannot {what} {}: {error}",
        "impossible de {what} {} : {error}",
        path.display()
    ))
}

pub(crate) fn failed(error: Error) -> CliError {
    CliError::Refused {
        status: error.status(),
        code: error.code().to_owned(),
        message: said(error.message()),
    }
}

/// A refusal of the core in the language asked for, where this side of the wire words it.
fn said(message: &str) -> String {
    let french = french().then(|| wzdr_core::refusals::french(message)).flatten();
    french.unwrap_or_else(|| message.to_owned())
}

pub(crate) fn no_path(error: std::io::Error) -> CliError {
    CliError::refused(tr!(
        "the running program has no path: {error}",
        "le programme en cours n'a pas de chemin : {error}"
    ))
}

fn now() -> Timestamp {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Timestamp::try_from(since.as_millis()).unwrap_or(Timestamp::MAX)
}

fn make_home(home: &Path) -> Result<(), CliError> {
    // The tokens and the board are the user's alone.
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(home)
        .map_err(|e| io(pick("create", "créer"), home, e))
}

/// A file only its owner reads, replaced whole.
fn write_private(path: &Path, text: &str) -> Result<(), CliError> {
    let mut staged = path.as_os_str().to_owned();
    staged.push(".tmp");
    let staged = PathBuf::from(staged);
    let _ = fs::remove_file(&staged);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&staged)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&staged, path))
        .map_err(|e| io(pick("write", "écrire"), path, e))
}

/// The lock of the home, when nobody holds it: a server is alive exactly while it is held.
fn lock(home: &Path) -> Result<Option<File>, CliError> {
    let path = home.join("serve.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| io(pick("open", "ouvrir"), &path, e))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(io(pick("lock", "verrouiller"), &path, e)),
    }
}

fn already_running() -> CliError {
    CliError::refused(match server_info() {
        Some(info) => tr!(
            "a server is already running (pid {}, port {}): stop it with `wzdr stop`",
            "un serveur tourne déjà (pid {}, port {}) : arrêtez-le avec `wzdr stop`",
            info.pid,
            info.port
        ),
        None => tr!(
            "a server is already starting on this home",
            "un serveur démarre déjà sur ce dossier"
        ),
    })
}

type Parse = fn(&str) -> Result<(Config, Option<u32>), Error>;

/// `config.toml`, made at the first start. A file of an older shape is kept beside the migrated one
/// (plan §6.5).
fn load_config(home: &Path, parse: Parse) -> Result<Config, CliError> {
    let path = home.join("config.toml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let config = Config::initial();
            write_private(&path, &config.to_toml())?;
            return Ok(config);
        }
        Err(e) => return Err(io(pick("read", "lire"), &path, e)),
    };
    let (config, migrated) = parse(&text).map_err(failed)?;
    if let Some(from) = migrated {
        write_private(&home.join(format!("config.toml.v{from}.bak")), &text)?;
        write_private(&path, &config.to_toml())?;
    }
    Ok(config)
}

/// The configuration as it is, for a command that runs without a server: nothing is written.
pub(crate) fn read_config() -> Result<Config, CliError> {
    let path = home().join("config.toml");
    match fs::read_to_string(&path) {
        Ok(text) => Config::parse(&text).map(|(config, _)| config).map_err(failed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::initial()),
        Err(e) => Err(io(pick("read", "lire"), &path, e)),
    }
}

/// Whether a server answers on this home: `server.json` names a port and `/api/health` answers there.
pub(crate) fn answers() -> bool {
    server_info().is_some_and(|info| healthy(info.port))
}

/// `wzdr serve --detach` from inside another command: the same function, the same line, the same
/// refusals. `port` is the one to take, else the one of `config.toml`.
pub(crate) fn start_detached(port: Option<u16>) -> Result<(), CliError> {
    let home = home();
    make_home(&home)?;
    detach(&home, port)
}

/// `wzdr stop`, then a start on `port`: a server reads `config.toml` only at its start.
pub(crate) fn restart(port: Option<u16>) -> Result<(), CliError> {
    stop()?;
    start_detached(port)
}

/// `config.toml`, replaced whole by the writer of private files.
pub(crate) fn write_config(config: &Config) -> Result<(), CliError> {
    let home = home();
    make_home(&home)?;
    replace_config(&home, config)
}

/// A file of an older version that no start has migrated yet is kept beside, as a start keeps it.
fn replace_config(home: &Path, config: &Config) -> Result<(), CliError> {
    let path = home.join("config.toml");
    if let Ok(text) = fs::read_to_string(&path)
        && let Ok((_, Some(from))) = Config::parse(&text)
    {
        write_private(&home.join(format!("config.toml.v{from}.bak")), &text)?;
    }
    write_private(&path, &config.to_toml())
}

pub fn run(args: &ServeArgs) -> Result<(), CliError> {
    let home = home();
    make_home(&home)?;
    if args.detach {
        return detach(&home, args.port);
    }
    let Some(held) = lock(&home)? else { return Err(already_running()) };
    // An explicit start: the stop that came before is over.
    let _ = fs::remove_file(home.join(STOPPED_MARKER));
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_ansi(false).init();
    let runtime =
        tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| {
            CliError::refused(tr!(
                "cannot start the runtime: {e}",
                "impossible de lancer le runtime : {e}"
            ))
        })?;
    let served = runtime.block_on(serve(&home, args.port));
    // The lock goes last: until here the server is alive.
    drop(runtime);
    drop(held);
    served
}

async fn serve(home: &Path, port: Option<u16>) -> Result<(), CliError> {
    let config = load_config(home, Config::parse)?;
    // Listening for the signals before anybody can learn the pid: none is lost.
    let heard = |kind| {
        signal(kind).map_err(|e| {
            CliError::refused(tr!(
                "cannot listen to signals: {e}",
                "impossible d'écouter les signaux : {e}"
            ))
        })
    };
    let mut terminate = heard(SignalKind::terminate())?;
    let mut interrupt = heard(SignalKind::interrupt())?;
    let mut hangup = heard(SignalKind::hangup())?;

    let wanted = port.unwrap_or(config.server.port);
    let listener = wzdr_server::bind(wanted).await.map_err(|e| busy(wanted, &e))?;
    let port = listener.local_addr().map_err(|e| busy(wanted, &Error::Internal(e.to_string())))?;
    let port = port.port();

    let started_at = now();
    let store = Store::open(&home.join("wzdr.db"), &home.join("backups"), started_at);
    let store = Arc::new(store.map_err(failed)?);
    if let Some((user, lead)) = store.ensure_tokens(started_at).map_err(failed)? {
        write_private(&home.join("token"), &format!("{user}\n"))?;
        write_private(&home.join("lead.token"), &format!("{lead}\n"))?;
    }

    // Written before the engine starts: the port the agents are given is read from it.
    let info = ServerInfo { pid: std::process::id(), port, started_at, version: VERSION.into() };
    let server_json = home.join("server.json");
    let text = serde_json::to_string(&info).map_err(|e| CliError::refused(e.to_string()))?;
    write_private(&server_json, &text)?;

    let schema = store.schema_version().map_err(failed)?;
    let started = json!({"version": VERSION, "schema": schema});
    let engine = store.note_system("server.started", started, started_at).and_then(|()| {
        let engine = EngineConfig {
            home: home.to_owned(),
            config,
            fake_harness: fake_harness(),
            tick_ms: TICK_MS,
            version: VERSION,
        };
        Engine::start(store.clone(), engine)
    });
    let engine = match engine {
        Ok(engine) => engine,
        Err(error) => {
            let _ = fs::remove_file(&server_json);
            return Err(failed(error));
        }
    };

    let asked = std::env::var("WZDR_FAKE_HANDOVER_GRACE_MS").ok();
    engine.set_handover_grace_ms(handover_grace_ms(fake_harness(), asked.as_deref()));

    let closing = store.clone();
    let state = AppState {
        store,
        engine: engine.clone(),
        watch: Arc::new(LeadWatch::new()),
        started_at,
        port,
        version: VERSION,
    };
    tracing::info!("serving on http://127.0.0.1:{port}");
    let stopping = engine.clone();
    let shutdown = Box::pin(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
            _ = hangup.recv() => {}
        }
        // The runs end first: their agents still reach the board while they do.
        stopping.shutdown().await;
    });
    let served = wzdr_server::serve(state, listener, shutdown).await;
    // A server that failed on its own leaves no run behind either.
    engine.shutdown().await;
    // The runs are over, nothing writes any more: the board is whole in `wzdr.db`, not beside it in the journal.
    if let Err(error) = closing.checkpoint() {
        tracing::warn!("the write-ahead file was not folded at stop: {}", error.message());
    }
    let _ = fs::remove_file(&server_json);
    served.map_err(failed)
}

/// `WZDR_FAKE_HARNESS=1` registers the harness of the tests (plan §10.5).
pub(crate) fn fake_harness() -> bool {
    std::env::var("WZDR_FAKE_HARNESS").is_ok_and(|value| value == "1")
}

/// The grace of a run that handed over: `HANDOVER_GRACE_MS`. Beside the harness of the tests, and only
/// there, `WZDR_FAKE_HANDOVER_GRACE_MS` shortens it: a scenario cannot wait five minutes at every run.
fn handover_grace_ms(fake_harness: bool, asked: Option<&str>) -> u64 {
    let asked = asked.filter(|_| fake_harness).and_then(|ms| ms.parse().ok());
    asked.unwrap_or(HANDOVER_GRACE_MS)
}

fn busy(port: u16, error: &Error) -> CliError {
    let named = server_info()
        .map(|info| {
            tr!(
                " (server.json names pid {} on port {})",
                " (server.json nomme le pid {} sur le port {})",
                info.pid,
                info.port
            )
        })
        .unwrap_or_default();
    CliError::refused(tr!(
        "port {port} cannot be used{named}: {}",
        "le port {port} ne peut pas servir{named} : {}",
        said(error.message())
    ))
}

/// The same command without `--detach`, away from this terminal, and the wait for its first answer.
fn detach(home: &Path, port: Option<u16>) -> Result<(), CliError> {
    match lock(home)? {
        Some(free) => drop(free),
        None => return Err(already_running()),
    }
    let exe = std::env::current_exe().map_err(no_path)?;
    let log_path = home.join("server.log");
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&log_path)
        .map_err(|e| io(pick("open", "ouvrir"), &log_path, e))?;
    let from = log.metadata().map(|m| m.len()).unwrap_or_default();
    let errors = log.try_clone().map_err(|e| io(pick("open", "ouvrir"), &log_path, e))?;

    let mut command = new_session(&exe);
    command.arg("serve");
    if let Some(port) = port {
        command.arg("--port").arg(port.to_string());
    }
    command.env("WZDR_HOME", home).current_dir(home);
    command.stdin(Stdio::null()).stdout(log).stderr(errors);
    let mut child = command.spawn().map_err(|e| io(pick("start", "lancer"), &exe, e))?;

    let deadline = Instant::now() + START_WAIT;
    loop {
        if let Some(status) =
            child.try_wait().map_err(|e| io(pick("wait for", "attendre"), &exe, e))?
        {
            return Err(CliError::refused(tr!(
                "the server ended at its start ({status}): {}",
                "le serveur s'est arrêté au démarrage ({status}) : {}",
                since(&log_path, from)
            )));
        }
        if let Some(info) = server_info().filter(|info| info.pid == child.id())
            && healthy(info.port)
        {
            // News, not a body: stdout stays what `--json` promises.
            let answers = tr!(
                "The server answers on http://127.0.0.1:{} (pid {}).",
                "Le serveur répond sur http://127.0.0.1:{} (pid {}).",
                info.port,
                info.pid
            );
            let _ = writeln!(std::io::stderr(), "{answers}");
            return Ok(());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CliError::Unreachable(tr!(
                "the server did not answer within {} s: {}",
                "le serveur n'a pas répondu en {} s : {}",
                START_WAIT.as_secs(),
                since(&log_path, from)
            )));
        }
        std::thread::sleep(POLL);
    }
}

/// The program in a session of its own where the machine has `setsid`, else in a process group of
/// its own: either way what ends this terminal does not reach it.
fn new_session(exe: &Path) -> Command {
    let setsid = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).map(|dir| dir.join("setsid")).find(|file| file.is_file())
    });
    match setsid {
        // Not the leader of a group, `setsid` makes the session and becomes the program: same pid.
        Some(setsid) => {
            let mut command = Command::new(setsid);
            command.arg(exe);
            command
        }
        None => {
            let mut command = Command::new(exe);
            command.process_group(0);
            command
        }
    }
}

/// What the log gained since `from`, its last lines on one.
fn since(log: &Path, from: u64) -> String {
    let text = fs::read(log).unwrap_or_default();
    let from = usize::try_from(from).unwrap_or(usize::MAX).min(text.len());
    let text = String::from_utf8_lossy(&text[from..]);
    let mut lines: Vec<&str> = text.lines().rev().take(5).collect();
    lines.reverse();
    if lines.is_empty() { tr!("see {}", "voir {}", log.display()) } else { lines.join(" / ") }
}

/// Whether `/api/health`, the one route without a token, answers there.
pub(crate) fn healthy(port: u16) -> bool {
    let agent = ureq::config::Config::builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(1)))
        .build()
        .new_agent();
    agent.get(format!("http://127.0.0.1:{port}/api/health")).call().is_ok()
}

pub fn stop() -> Result<(), CliError> {
    let home = home();
    let nobody = || CliError::Unreachable(tr!("no server is running", "aucun serveur ne tourne"));
    if !home.is_dir() {
        return Err(nobody());
    }
    if let Some(free) = lock(&home)? {
        // What a killed server left behind.
        let _ = fs::remove_file(home.join("server.json"));
        drop(free);
        return Err(nobody());
    }
    let info = server_info().ok_or_else(|| {
        CliError::refused(tr!(
            "a server is starting and has not named itself yet: try again",
            "un serveur démarre et ne s'est pas encore nommé : réessayez"
        ))
    })?;
    // Before the signal: the shell that sees the server go must already find the word that it is not to come back.
    let marker = home.join(STOPPED_MARKER);
    write_private(&marker, "stopped by `wzdr stop`\n")?;
    // `kill` the program: sending a signal ourselves takes `unsafe`.
    let sent = Command::new("kill").arg(info.pid.to_string()).status();
    if !sent.as_ref().is_ok_and(std::process::ExitStatus::success) {
        let _ = fs::remove_file(&marker);
        return Err(CliError::refused(tr!(
            "cannot signal the server, pid {}",
            "impossible de signaler le serveur, pid {}",
            info.pid
        )));
    }
    let deadline = Instant::now() + STOP_WAIT;
    while lock(&home)?.is_none() {
        if Instant::now() >= deadline {
            return Err(CliError::Timeout);
        }
        std::thread::sleep(POLL);
    }
    let stopped =
        tr!("The server (pid {}) is stopped.", "Le serveur (pid {}) est arrêté.", info.pid);
    let _ = writeln!(std::io::stderr(), "{stopped}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn the_grace_of_a_hand_over_is_five_minutes_but_for_the_harness_of_the_tests() {
        assert_eq!(HANDOVER_GRACE_MS, 300_000);
        assert_eq!(handover_grace_ms(false, None), HANDOVER_GRACE_MS);
        assert_eq!(handover_grace_ms(true, None), HANDOVER_GRACE_MS);
        assert_eq!(handover_grace_ms(true, Some("4000")), 4000);
        assert_eq!(handover_grace_ms(false, Some("4000")), HANDOVER_GRACE_MS, "a user's server");
        assert_eq!(handover_grace_ms(true, Some("a while")), HANDOVER_GRACE_MS);
    }

    #[test]
    fn t4_an_older_config_is_migrated_and_kept() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("config.toml");
        let old = "config_version = 1\n\n[server]\nport = 4242\n";
        fs::write(&path, old).unwrap();

        let config = load_config(home.path(), Config::parse).unwrap();

        assert_eq!(config.server.port, 4242);
        let kept = home.path().join("config.toml.v1.bak");
        assert_eq!(fs::read_to_string(&kept).unwrap(), old);
        assert_eq!(fs::metadata(&kept).unwrap().permissions().mode() & 0o777, 0o600);
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(Config::parse(&written).unwrap(), (config, None));

        // Of the current version: nothing more is written.
        fs::remove_file(&kept).unwrap();
        load_config(home.path(), Config::parse).unwrap();
        assert!(!kept.exists());

        // A command that writes the file before any start keeps the older one too.
        fs::write(&path, old).unwrap();
        replace_config(home.path(), &Config::initial()).unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), old);
    }
}
