//! Shared server state and lead watch tracking (plan §11.3).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{broadcast, watch};
use wzdr_core::error::Error;
use wzdr_core::model::{Event, Timestamp};
use wzdr_core::ports::EnginePort;
use wzdr_store::Store;

use crate::reply::ReplyError;

/// How long after `POST /api/lead/session` the lead counts as present without an active `wait`.
const LEAD_TTL_MS: Timestamp = 300_000;

/// State shared with all HTTP handlers and passed to `router`.
#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Store>,
    pub engine: Arc<dyn EnginePort>,
    pub watch: Arc<LeadWatch>,
    pub started_at: Timestamp,
    pub port: u16,
    pub version: &'static str,
}

#[derive(Default)]
struct WatchInner {
    waits: usize,
    last_seen: Option<Timestamp>,
}

/// Tracks whether the lead session is connected (`wait`) and when it was last seen.
pub struct LeadWatch {
    inner: Mutex<WatchInner>,
}

impl LeadWatch {
    pub fn new() -> LeadWatch {
        LeadWatch { inner: Mutex::new(WatchInner::default()) }
    }

    pub fn armed(&self) -> bool {
        lock(&self.inner).waits > 0
    }

    pub fn present(&self, now: Timestamp) -> bool {
        let inner = lock(&self.inner);
        inner.waits > 0 || inner.last_seen.is_some_and(|at| now.saturating_sub(at) <= LEAD_TTL_MS)
    }

    pub(crate) fn seen(&self, now: Timestamp) {
        lock(&self.inner).last_seen = Some(now);
    }

    pub(crate) fn arm(&self) -> WaitGuard<'_> {
        lock(&self.inner).waits += 1;
        WaitGuard { watch: self }
    }
}

impl Default for LeadWatch {
    fn default() -> Self {
        Self::new()
    }
}

/// Decrements the active wait count even if the HTTP request is cancelled.
pub(crate) struct WaitGuard<'a> {
    watch: &'a LeadWatch,
}

impl Drop for WaitGuard<'_> {
    fn drop(&mut self) {
        let mut inner = lock(&self.watch.inner);
        inner.waits = inner.waits.saturating_sub(1);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Internal Axum state adding the live event broadcast channel and shutdown signal.
#[derive(Clone)]
pub(crate) struct ServerState {
    pub app: AppState,
    pub broadcast: broadcast::Sender<Event>,
    pub shutdown: watch::Sender<bool>,
    pub codes: Arc<crate::codes::Codes>,
    pub sessions: Arc<crate::sessions::Sessions>,
    pub tickets: Arc<crate::codes::Tickets>,
}

/// Resolves once server shutdown has been requested (or the watch channel closes).
pub(crate) async fn wait_shutdown(rx: &mut watch::Receiver<bool>) {
    let _ = rx.wait_for(|&stopped| stopped).await;
}

impl ServerState {
    pub async fn store<T, F>(&self, f: F) -> Result<T, ReplyError>
    where
        T: Send + 'static,
        F: FnOnce(&Store) -> Result<T, Error> + Send + 'static,
    {
        let store = Arc::clone(&self.app.store);
        let result = tokio::task::spawn_blocking(move || f(&store))
            .await
            .map_err(|e| Error::Internal(format!("blocking task failed: {e}")))?;
        result.map_err(ReplyError::from)
    }

    pub async fn engine<T, F>(&self, f: F) -> Result<T, ReplyError>
    where
        T: Send + 'static,
        F: FnOnce(&dyn EnginePort) -> Result<T, Error> + Send + 'static,
    {
        let engine = Arc::clone(&self.app.engine);
        let result = tokio::task::spawn_blocking(move || f(engine.as_ref()))
            .await
            .map_err(|e| Error::Internal(format!("blocking task failed: {e}")))?;
        result.map_err(ReplyError::from)
    }
}
