//! `wzdr deliver` (plan §14): declared here, built by the card of the deliverables.

use clap::Args;

use crate::client::{CliError, Client, Out};

#[derive(Args)]
// Read by the body, which is not built yet.
#[allow(dead_code)]
pub struct DeliverArgs {
    /// The card's number
    pub card: i64,
    /// A file of the card's work folder or worktree
    pub file: String,
    /// Where it belongs: `<domain>/<element>`
    #[arg(long, value_name = "DOMAIN/ELEMENT")]
    pub element: String,
    /// What the file is
    #[arg(long, value_name = "TEXT")]
    pub what: Option<String>,
}

pub fn deliver(_client: &Client, _out: &Out, _args: &DeliverArgs) -> Result<(), CliError> {
    Err(CliError::Refused { status: 500, code: "internal".into(), message: "not built".into() })
}
