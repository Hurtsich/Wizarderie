//! The HTTP face of the store (plan §13).

mod auth;
mod clock;
mod openapi;
mod reply;
pub mod routes;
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
use wzdr_core::error::Error;

use crate::reply::ReplyError;
use crate::state::ServerState;

pub use clock::now;
pub use openapi::openapi;
pub use routes::ROUTES;
pub use state::{AppState, LeadWatch};

/// Builds the Axum router serving `/api` routes, JSON `/api/*` 404s, and the embedded web UI.
pub fn router(state: AppState) -> axum::Router {
    let broadcast = stream::spawn_pump(Arc::clone(&state.store));
    let server_state = ServerState { app: state, broadcast };
    let (api, _) = routes::api_router().split_for_parts();

    api.route("/api", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
        .fallback(ui::serve_ui)
        .layer(middleware::from_fn_with_state(server_state.clone(), auth::require_auth_and_origin))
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
    let app = router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(|e| Error::Internal(format!("server error: {e}")))
}
