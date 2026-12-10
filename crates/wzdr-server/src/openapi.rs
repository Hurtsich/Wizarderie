//! OpenAPI document built from the same `utoipa-axum` router that serves requests.

use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::routes;

#[derive(OpenApi)]
#[openapi(info(
    title = "wzdr",
    description = "HTTP routes, tokens, the live stream, the OpenAPI document, the page's files.",
    license(name = "Apache-2.0", identifier = "Apache-2.0"),
))]
struct ApiDoc;

/// Builds the OpenAPI 3.1 document from all registered routes.
pub fn openapi() -> utoipa::openapi::OpenApi {
    OpenApiRouter::with_openapi(ApiDoc::openapi()).merge(routes::api_router()).split_for_parts().1
}
