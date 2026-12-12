//! `wzdr gesture`: ask the user to do what only a human can.

use clap::Args;
use serde_json::json;

use super::{Context, card_line, text_or_stdin};
use crate::client::CliError;

#[derive(Args)]
pub struct GestureArgs {
    /// The asking card's number
    card: i64,
    /// What the user does, in a line
    #[arg(allow_hyphen_values = true)]
    title: String,
    /// Why, the exact commands, what can go wrong and how to undo; `-` reads standard input
    #[arg(short = 'd', long, value_name = "TEXT", allow_hyphen_values = true)]
    description: String,
    /// Freeze the asking card until the user has done it
    #[arg(long)]
    freeze: bool,
}

pub fn gesture(context: &Context, args: &GestureArgs) -> Result<(), CliError> {
    let body = json!({
        "title": args.title,
        "description": text_or_stdin(&args.description)?,
        "freeze": args.freeze,
    });
    context.send("POST", &format!("/api/cards/{}/gestures", args.card), &body, &card_line)
}
