//! Lead PTY session management for the desktop shell.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use wzdr_pty::{PtyCommand, PtySession, PtySize};

use crate::server::ServerManager;

const SPEC_TIMEOUT: Duration = Duration::from_secs(5);
const SCROLLBACK_BYTES: usize = 256 * 1024;

/// Result of `lead_start`: whether an existing PTY was re-attached, plus any buffered output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeadStarted {
    pub resumed: bool,
    pub scrollback: Vec<u8>,
}

/// Launch specification returned by `GET /api/lead/spec`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LeadLaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub resumed: bool,
}

/// Non-blocking byte sink for PTY output; an empty slice signals EOF / process exit.
pub type DataSink = Arc<dyn Fn(&[u8]) + Send + Sync>;

struct OutputState {
    scrollback: VecDeque<u8>,
    sink: Option<DataSink>,
}

struct ActiveLead {
    pty: Arc<PtySession>,
    output: Arc<Mutex<OutputState>>,
}

struct EofGuard {
    output: Arc<Mutex<OutputState>>,
}

impl Drop for EofGuard {
    fn drop(&mut self) {
        let cb = lock_unpoison(&self.output).sink.clone();
        if let Some(cb) = cb {
            cb(&[]);
        }
    }
}

/// Owns the single interactive lead PTY session and routes output to the active IPC channel.
#[derive(Default)]
pub struct LeadManager {
    session: Mutex<Option<ActiveLead>>,
}

impl LeadManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts or re-attaches to the lead PTY session using a custom spec provider.
    pub fn start_with<F>(
        &self,
        cols: u16,
        rows: u16,
        sink: DataSink,
        get_spec: F,
    ) -> Result<LeadStarted, String>
    where
        F: FnOnce() -> Result<LeadLaunchSpec, String>,
    {
        let mut guard = lock_unpoison(&self.session);
        if let Some(active) = guard.as_ref()
            && active.pty.exit_code().is_none()
        {
            let scrollback = {
                let mut out = lock_unpoison(&active.output);
                out.sink = Some(sink);
                out.scrollback.make_contiguous().to_vec()
            };
            let _ = active.pty.resize(PtySize { cols, rows });
            return Ok(LeadStarted { resumed: true, scrollback });
        }

        if let Some(finished) = guard.take() {
            finished.pty.close();
        }

        let spec = get_spec()?;
        // The application's terminal is a terminal of the user's session (plan I3 §11, Q5).
        let env = launch_env(std::env::vars_os(), &spec.env);
        let cmd = PtyCommand { program: spec.program, args: spec.args, env, cwd: spec.cwd };

        let output_slot = Arc::new(Mutex::new(OutputState {
            scrollback: VecDeque::with_capacity(SCROLLBACK_BYTES),
            sink: Some(sink),
        }));
        let reader_output = Arc::clone(&output_slot);
        let eof_guard = EofGuard { output: Arc::clone(&output_slot) };

        let pty = PtySession::spawn(
            &cmd,
            PtySize { cols, rows },
            Box::new(move |bytes| {
                let _keep_alive = &eof_guard;
                if bytes.is_empty() {
                    return;
                }
                let cb = {
                    let mut out = lock_unpoison(&reader_output);
                    push_scrollback(&mut out.scrollback, bytes);
                    out.sink.clone()
                };
                if let Some(cb) = cb {
                    cb(bytes);
                }
            }),
        )
        .map_err(|e| format!("failed to spawn lead PTY: {e}"))?;

        *guard = Some(ActiveLead { pty: Arc::new(pty), output: output_slot });
        Ok(LeadStarted { resumed: spec.resumed, scrollback: Vec::new() })
    }

    /// Writes input bytes to the active lead PTY.
    pub fn write(&self, data: &[u8]) -> Result<(), String> {
        let pty = {
            let guard = lock_unpoison(&self.session);
            let Some(active) = guard.as_ref() else {
                return Err("no active lead session".to_owned());
            };
            Arc::clone(&active.pty)
        };
        pty.write(data).map_err(|e| format!("lead PTY write failed: {e}"))
    }

    /// Resizes the active lead PTY.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let pty = {
            let guard = lock_unpoison(&self.session);
            let Some(active) = guard.as_ref() else {
                return Err("no active lead session".to_owned());
            };
            Arc::clone(&active.pty)
        };
        pty.resize(PtySize { cols, rows }).map_err(|e| format!("lead PTY resize failed: {e}"))
    }

    /// Closes the active lead PTY (`SIGHUP`), idempotently.
    pub fn stop(&self) {
        let active = lock_unpoison(&self.session).take();
        if let Some(active) = active {
            lock_unpoison(&active.output).sink = None;
            active.pty.close();
        }
    }
}

/// What the terminal's command starts with: `inherited` — the environment as the system gives it,
/// `std::env::vars_os()` — without `WZDR_TOKEN` and without any variable whose name or value is not
/// UTF-8, and without `WZDR_LANG` (the lead is an agent: its command line stays English), then `launch` over it: the launch wins on a name both have, and its `WZDR_TOKEN` is the only
/// one there is (measured, Q10). This is the one place where the system's strings become text; the
/// reading that returns text panics on a variable that is not.
pub fn launch_env(
    inherited: impl Iterator<Item = (OsString, OsString)>,
    launch: &[(String, String)],
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = inherited
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .filter(|(name, _)| {
            name != "WZDR_TOKEN"
                && name != "WZDR_LANG"
                && !launch.iter().any(|(set, _)| set == name)
        })
        .collect();
    env.extend(launch.iter().cloned());
    env
}

/// Fetches `GET /api/lead/spec` from the running server using the user token.
pub fn fetch_lead_spec(url: &str, token: &str) -> Result<LeadLaunchSpec, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(SPEC_TIMEOUT)).build();
    let agent = ureq::Agent::new_with_config(config);
    let endpoint = format!("{}/api/lead/spec", url.trim_end_matches('/'));
    let mut response = agent
        .get(&endpoint)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| format!("GET /api/lead/spec failed: {e}"))?;

    response
        .body_mut()
        .read_json::<LeadLaunchSpec>()
        .map_err(|e| format!("invalid /api/lead/spec response: {e}"))
}

/// Tauri command: starts or re-attaches to the lead PTY session.
#[tauri::command]
pub async fn lead_start(
    cols: u16,
    rows: u16,
    on_data: tauri::ipc::Channel<Vec<u8>>,
    server: tauri::State<'_, ServerManager>,
    lead: tauri::State<'_, Arc<LeadManager>>,
) -> Result<LeadStarted, String> {
    let info = server.server_info().await?;
    let manager = Arc::clone(&lead);
    let sink: DataSink = Arc::new(move |bytes| {
        let _ = on_data.send(bytes.to_vec());
    });

    tokio::task::spawn_blocking(move || {
        manager.start_with(cols, rows, sink, || fetch_lead_spec(&info.url, &info.token))
    })
    .await
    .map_err(|e| format!("lead_start task failed: {e}"))?
}

/// Tauri command: sends keystrokes to the active lead PTY.
#[tauri::command]
pub async fn lead_write(
    data: Vec<u8>,
    lead: tauri::State<'_, Arc<LeadManager>>,
) -> Result<(), String> {
    let manager = Arc::clone(&lead);
    tokio::task::spawn_blocking(move || manager.write(&data))
        .await
        .map_err(|e| format!("lead_write task failed: {e}"))?
}

/// Tauri command: resizes the active lead PTY.
#[tauri::command]
pub async fn lead_resize(
    cols: u16,
    rows: u16,
    lead: tauri::State<'_, Arc<LeadManager>>,
) -> Result<(), String> {
    let manager = Arc::clone(&lead);
    tokio::task::spawn_blocking(move || manager.resize(cols, rows))
        .await
        .map_err(|e| format!("lead_resize task failed: {e}"))?
}

/// Tauri command: stops the active lead PTY (`SIGHUP`).
#[tauri::command]
pub async fn lead_stop(lead: tauri::State<'_, Arc<LeadManager>>) -> Result<(), String> {
    let manager = Arc::clone(&lead);
    tokio::task::spawn_blocking(move || manager.stop())
        .await
        .map_err(|e| format!("lead_stop task failed: {e}"))?;
    Ok(())
}

fn lock_unpoison<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

fn push_scrollback(ring: &mut VecDeque<u8>, chunk: &[u8]) {
    if chunk.len() >= SCROLLBACK_BYTES {
        ring.clear();
        ring.extend(&chunk[chunk.len() - SCROLLBACK_BYTES..]);
        return;
    }
    let overflow = (ring.len() + chunk.len()).saturating_sub(SCROLLBACK_BYTES);
    if overflow > 0 {
        ring.drain(..overflow);
    }
    ring.extend(chunk);
}
