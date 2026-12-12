//! `wzdr board`: the cards by column.

use clap::Args;
use serde_json::Value;

use super::{Context, card_line, encoded};
use crate::client::CliError;

const COLUMNS: [&str; 5] = ["backlog", "todo", "in_progress", "review", "done"];

#[derive(Args)]
pub struct BoardArgs {
    /// Only the cards of this project
    #[arg(long, value_name = "SLUG")]
    project: Option<String>,
    /// Only the cards the user holds: assigned to them, or for them to review
    #[arg(long)]
    mine: bool,
}

pub fn board(context: &Context, args: &BoardArgs) -> Result<(), CliError> {
    let mut query = Vec::new();
    if let Some(slug) = &args.project {
        query.push(format!("project={}", encoded(slug)));
    }
    if args.mine {
        query.push("holder=user".to_owned());
    }
    let path = match query.is_empty() {
        true => "/api/cards".to_owned(),
        false => format!("/api/cards?{}", query.join("&")),
    };
    context.get(&path, &columns)
}

fn columns(cards: &Value) -> String {
    let mut text = Vec::new();
    for column in COLUMNS {
        let held: Vec<&Value> = cards
            .as_array()
            .into_iter()
            .flatten()
            .filter(|card| card["status"] == column)
            .collect();
        if held.is_empty() {
            continue;
        }
        text.push(format!("{column} ({})", held.len()));
        text.extend(held.into_iter().map(|card| format!("  {}", card_line(card))));
    }
    if text.is_empty() { "The board is empty.".to_owned() } else { text.join("\n") }
}
