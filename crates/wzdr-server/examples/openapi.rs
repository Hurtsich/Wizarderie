//! Prints the OpenAPI document on stdout; `make types` turns it into `openapi.json`.

fn main() -> Result<(), serde_json::Error> {
    println!("{}", wzdr_server::openapi().to_pretty_json()?);
    Ok(())
}
