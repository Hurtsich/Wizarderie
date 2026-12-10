//! Prints the OpenAPI document on stdout; `make types` turns it into `openapi.json`.
//!
//! No route exists yet. The one schema is the probe of how the derive reads the types the model is
//! made of (`docs/decisions/2026-12-10-openapi-types.md`).

use utoipa::{OpenApi, ToSchema};

type Timestamp = i64;
type CardId = i64;

#[derive(ToSchema)]
#[allow(dead_code)]
struct Probe {
    card: CardId,
    ended_at: Option<Timestamp>,
    payload: serde_json::Value,
}

#[derive(OpenApi)]
#[openapi(info(title = "wzdr"), components(schemas(Probe)))]
struct Document;

fn main() -> Result<(), serde_json::Error> {
    println!("{}", Document::openapi().to_pretty_json()?);
    Ok(())
}
