//! The HTTP face of the store (plan §13).

mod auth;
mod clock;
mod codes;
mod openapi;
mod reply;
pub mod routes;
mod sessions;
mod state;
mod stream;
mod ui;

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use axum::extract::OriginalUri;
use axum::middleware;
use axum::routing::any;
use tokio::net::TcpListener;
use tokio::sync::watch;
use wzdr_core::error::Error;

use crate::reply::ReplyError;
use crate::state::ServerState;

pub use clock::now;
pub use openapi::openapi;
pub use routes::ROUTES;
pub use state::{AppState, LeadWatch};

/// Builds the Axum router serving `/api` routes, JSON `/api/*` 404s, and the embedded web UI.
pub fn router(state: AppState) -> axum::Router {
    let (shutdown_tx, _) = watch::channel(false);
    router_with_shutdown(state, shutdown_tx)
}

fn router_with_shutdown(state: AppState, shutdown: watch::Sender<bool>) -> axum::Router {
    let broadcast = stream::spawn_pump(Arc::clone(&state.store));
    let codes = Arc::default();
    let sessions = Arc::default();
    let tickets = Arc::default();
    let server_state = ServerState { app: state, broadcast, shutdown, codes, sessions, tickets };
    let (api, _) = routes::api_router().split_for_parts();

    api.route("/api", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
        .fallback(ui::serve_ui)
        .layer(middleware::from_fn_with_state(server_state.clone(), auth::require_auth_and_origin))
        .layer(middleware::from_fn(reply::speak_the_language_asked))
        .with_state(server_state)
}

async fn api_not_found(OriginalUri(uri): OriginalUri) -> ReplyError {
    ReplyError::not_found(format!("there is no route `{}`", uri.path()))
}

/// Binds `127.0.0.1:<port>` only (GC6). Passing `0` chooses any free local port.
pub async fn bind(port: u16) -> Result<TcpListener, Error> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpListener::bind(addr)
        .await
        .map_err(|e| Error::Internal(format!("could not bind 127.0.0.1:{port}: {e}")))
}

/// Serves the board until `shutdown` resolves.
pub async fn serve(
    state: AppState,
    listener: TcpListener,
    shutdown: Pin<Box<dyn Future<Output = ()> + Send>>,
) -> Result<(), Error> {
    let (shutdown_tx, _) = watch::channel(false);
    let app = router_with_shutdown(state, shutdown_tx.clone());
    let graceful = async move {
        shutdown.await;
        let _ = shutdown_tx.send(true);
    };
    axum::serve(listener, app)
        .with_graceful_shutdown(graceful)
        .await
        .map_err(|e| Error::Internal(format!("server error: {e}")))
}
