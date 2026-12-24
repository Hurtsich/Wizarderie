//! Embedded web assets from `app/dist` and SPA fallback.

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, HOST, X_FRAME_OPTIONS};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use rust_embed::RustEmbed;

use crate::state::ServerState;

#[derive(RustEmbed)]
#[folder = "../../app/dist"]
struct Assets;

const NOT_BUILT: &str = "The web page is not built yet: run `make build`.\n";

/// Serves a matching asset from `app/dist`, or `index.html` for client-side routes.
///
/// The page lives at `127.0.0.1` alone; `localhost` leads there. A browser tries `localhost` on `[::1]`
/// first, where another program can listen on this very port: it would be the page's origin, and be
/// handed both halves of a session opened there. One address is one session for every tab, too.
pub(crate) async fn serve_ui(
    State(state): State<ServerState>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let host = headers.get(HOST).and_then(|host| host.to_str().ok()).unwrap_or_default();
    if host.to_ascii_lowercase().starts_with("localhost") {
        let asked = uri.path_and_query().map_or("/", |asked| asked.as_str());
        let page = format!("http://127.0.0.1:{}{asked}", state.app.port);
        return Redirect::temporary(&page).into_response();
    }

    let path = uri.path().trim_start_matches('/');
    if !path.is_empty()
        && path != ".gitkeep"
        && let Some(file) = Assets::get(path)
    {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return response(StatusCode::OK, mime.as_ref(), file.data.into_owned());
    }

    match Assets::get("index.html") {
        Some(index) => {
            response(StatusCode::OK, "text/html; charset=utf-8", index.data.into_owned())
        }
        None => {
            response(StatusCode::OK, "text/plain; charset=utf-8", NOT_BUILT.as_bytes().to_vec())
        }
    }
}

/// No page shows the board in a frame: one served on another port of this host would show it signed in
/// — same host, same storage — under whatever it wants the user to click through.
fn response(status: StatusCode, content_type: &str, bytes: Vec<u8>) -> Response {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, content_type)
        .header(CONTENT_SECURITY_POLICY, "frame-ancestors 'none'")
        .header(X_FRAME_OPTIONS, "DENY")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
