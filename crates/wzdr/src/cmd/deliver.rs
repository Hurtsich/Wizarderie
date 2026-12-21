//! `wzdr deliver` (plan §14).

use crate::text::tr;
use clap::Args;
use serde_json::{Value, json};

use super::field;
use crate::client::{CliError, Client, Out};

#[derive(Args)]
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

pub fn deliver(client: &Client, out: &Out, args: &DeliverArgs) -> Result<(), CliError> {
    // The server reads the file: it needs the path from the root, not from here.
    let file = std::path::absolute(&args.file).map_err(|e| {
        CliError::Usage(tr!("`{}` is not a path: {e}", "`{}` n'est pas un chemin : {e}", args.file))
    })?;
    let Some(file) = file.to_str() else {
        return Err(CliError::Usage(tr!(
            "`{}` is not written in UTF-8",
            "`{}` n'est pas écrit en UTF-8",
            args.file
        )));
    };
    let body = json!({"file": file, "element": args.element, "what": args.what});
    let path = format!("/api/cards/{}/deliveries", args.card);
    let answer = client.send_raw("POST", &path, &body)?;
    out.body(&answer, &delivered)
}

fn delivered(row: &Value) -> String {
    tr!(
        "delivered {} to deliverables/{}/{}/ for card #{}",
        "{} livré dans deliverables/{}/{}/ pour la carte #{}",
        field(row, "file"),
        field(row, "domain"),
        field(row, "element"),
        field(row, "card_id")
    )
}
