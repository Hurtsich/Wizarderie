//! Server discovery and detached startup for the desktop shell.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

const HEALTH_TIMEOUT: Duration = Duration::from_millis(500);
const START_WAIT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Left in `<home>` by `wzdr stop`; `wzdr serve` and the launch of the shell lift it.
const STOPPED_MARKER: &str = "stopped";
/// What the page reads when the server was stopped on purpose.
pub const STOPPED_MESSAGE: &str = "server_stopped: the server was stopped with `wzdr stop`; start it with `wzdr serve` and the window follows";

/// Connection details returned to the frontend over Tauri IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub url: String,
    pub token: String,
}

#[derive(Debug, Deserialize)]
struct ServerFile {
    port: u16,
}

/// Serializes server discovery and detached startup across concurrent callers.
pub struct ServerManager {
    home_override: Option<PathBuf>,
    program_override: Option<PathBuf>,
    path_override: Option<OsString>,
    lock: Mutex<()>,
}

impl Default for ServerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerManager {
    pub fn new() -> Self {
        Self {
            home_override: None,
            program_override: None,
            path_override: None,
            lock: Mutex::new(()),
        }
    }

    #[allow(dead_code)]
    pub fn with_home(home: PathBuf, program: Option<PathBuf>) -> Self {
        Self {
            home_override: Some(home),
            program_override: program,
            path_override: None,
            lock: Mutex::new(()),
        }
    }

    #[allow(dead_code)]
    pub fn with_home_and_path(home: PathBuf, path: OsString) -> Self {
        Self {
            home_override: Some(home),
            program_override: None,
            path_override: Some(path),
            lock: Mutex::new(()),
        }
    }

    /// The window opening is an explicit start: a stop from before it does not hold.
    pub fn clear_stop_marker(&self) {
        let _ = fs::remove_file(self.home().join(STOPPED_MARKER));
    }

    fn home(&self) -> PathBuf {
        if let Some(home) = &self.home_override {
            return home.clone();
        }
        default_home()
    }

    /// Returns the running server's URL and user token, starting `wzdr serve --detach` if needed.
    pub async fn server_info(&self) -> Result<ServerInfo, String> {
        let _guard = self.lock.lock().await;
        let home = self.home();
        let program_override = self.program_override.clone();
        let path_override = self.path_override.clone();
        let explicit_home = self.home_override.is_some();

        tokio::task::spawn_blocking(move || {
            ensure_server(
                &home,
                program_override.as_deref(),
                path_override.as_deref(),
                explicit_home,
            )
        })
        .await
        .map_err(|e| format!("server task failed: {e}"))?
    }
}

/// Tauri command: finds a healthy server or spawns `wzdr serve --detach` and returns its URL and token.
#[tauri::command]
pub async fn server_info(state: tauri::State<'_, ServerManager>) -> Result<ServerInfo, String> {
    state.server_info().await
}

pub fn default_home() -> PathBuf {
    let set = std::env::var_os("WZDR_HOME").filter(|value| !value.is_empty());
    let home = match set {
        Some(path) => PathBuf::from(path),
        None => dirs::data_dir().unwrap_or_else(|| PathBuf::from(".local/share")).join("wzdr"),
    };
    std::path::absolute(&home).unwrap_or(home)
}

fn ensure_server(
    home: &Path,
    program_override: Option<&Path>,
    path_override: Option<&OsStr>,
    explicit_home: bool,
) -> Result<ServerInfo, String> {
    if let Some(url) = healthy_url_from_file(home) {
        let token = read_user_token(home)?;
        return Ok(ServerInfo { url, token });
    }

    if home.join(STOPPED_MARKER).exists() {
        return Err(STOPPED_MESSAGE.to_owned());
    }

    let program = resolve_wzdr_binary(program_override, path_override);
    let mut cmd = Command::new(&program);
    cmd.args(["serve", "--detach"]);
    if explicit_home {
        cmd.env("WZDR_HOME", home);
    }
    if let Some(path) = path_override {
        cmd.env("PATH", path);
    }
    // The words before the colon are what the page reads the cause in.
    let output = cmd.output().map_err(|e| {
        let cause = match e.kind() {
            std::io::ErrorKind::NotFound => "binary_missing",
            _ => "start_failed",
        };
        format!("{cause}: cannot run {} serve --detach: {e}", program.display())
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let detail =
            if stderr.is_empty() { format!("exit status {}", output.status) } else { stderr };
        return Err(format!("start_failed: wzdr serve --detach failed: {detail}"));
    }

    let deadline = Instant::now() + START_WAIT;
    loop {
        if let Some(url) = healthy_url_from_file(home) {
            let token = read_user_token(home)?;
            return Ok(ServerInfo { url, token });
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "start_failed: the server did not answer /api/health within {} s",
                START_WAIT.as_secs()
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn healthy_url_from_file(home: &Path) -> Option<String> {
    let raw = fs::read(home.join("server.json")).ok()?;
    let info: ServerFile = serde_json::from_slice(&raw).ok()?;
    if info.port == 0 {
        return None;
    }
    let url = format!("http://127.0.0.1:{}", info.port);
    if check_health(&url) { Some(url) } else { None }
}

fn check_health(base_url: &str) -> bool {
    let config = ureq::Agent::config_builder().timeout_global(Some(HEALTH_TIMEOUT)).build();
    let agent = ureq::Agent::new_with_config(config);
    match agent.get(&format!("{base_url}/api/health")).call() {
        Ok(resp) => resp.status() == 200,
        Err(_) => false,
    }
}

fn read_user_token(home: &Path) -> Result<String, String> {
    let path = home.join("token");
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read user token at {}: {e}", path.display()))?;
    Ok(raw.trim().to_owned())
}

fn resolve_wzdr_binary(override_path: Option<&Path>, path_override: Option<&OsStr>) -> PathBuf {
    if let Some(path) = override_path {
        return path.to_path_buf();
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sidecar = dir.join("wzdr");
        if sidecar.is_file() {
            return sidecar;
        }
    }
    if let Some(path) = path_override {
        for dir in std::env::split_paths(path) {
            let candidate = dir.join("wzdr");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("wzdr")
}
