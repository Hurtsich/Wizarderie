//! Embedded web assets from `app/dist` and SPA fallback.

use axum::body::Body;
use axum::http::header::CONTENT_TYPE;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../app/dist"]
struct Assets;

const NOT_BUILT: &str = "The web page is not built yet: run `make build`.\n";

/// Serves a matching asset from `app/dist`, or `index.html` for client-side routes.
pub(crate) async fn serve_ui(uri: Uri) -> Response {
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

fn response(status: StatusCode, content_type: &str, bytes: Vec<u8>) -> Response {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, content_type)
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
