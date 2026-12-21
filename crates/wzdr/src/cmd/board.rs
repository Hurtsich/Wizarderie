//! `wzdr board`: the cards by column.

use crate::text::pick;
use clap::Args;
use serde_json::Value;

use super::{Context, card_line, encoded, field};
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
    let client = context.client()?;
    let projects = client.get("/api/projects")?;
    let body = client.get_raw(&path)?;
    context.out.body(&body, &|cards| blocks(&projects, cards, args))
}

/// A card that is not open: `done` and merged.
fn is_open(card: &Value) -> bool {
    !(card["status"] == "done" && !card["merged_sha"].is_null())
}

/// A block a project that has a lane (not archived, and not `done` with no open card), by name — or the
/// columns alone when there is one lane.
fn blocks(projects: &Value, cards: &Value, args: &BoardArgs) -> String {
    let cards: Vec<&Value> = cards.as_array().into_iter().flatten().collect();
    let mut lanes: Vec<(&Value, Vec<&Value>)> = Vec::new();
    for project in projects.as_array().into_iter().flatten() {
        let held: Vec<&Value> =
            cards.iter().copied().filter(|card| card["project_id"] == project["id"]).collect();
        let open = held.iter().filter(|card| is_open(card)).count();
        let named = args.project.as_deref().is_none_or(|slug| project["slug"] == slug);
        let drawn = project["archived_at"].is_null()
            && (project["status"] != "done" || open > 0)
            && (!args.mine || !held.is_empty());
        if named && drawn {
            lanes.push((project, held));
        }
    }
    match lanes.as_slice() {
        [] => pick("The board is empty.", "Le tableau est vide.").to_owned(),
        [(_, held)] => columns(held),
        _ => lanes
            .iter()
            .map(|(project, held)| {
                let open = held.iter().filter(|card| is_open(card)).count();
                format!(
                    "== {} [{}] {} ({open})\n{}",
                    field(project, "slug"),
                    field(project, "status"),
                    field(project, "name"),
                    columns(held)
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn columns(cards: &[&Value]) -> String {
    let mut text = Vec::new();
    for column in COLUMNS {
        let held: Vec<&&Value> = cards.iter().filter(|card| card["status"] == column).collect();
        if held.is_empty() {
            continue;
        }
        text.push(format!("{column} ({})", held.len()));
        text.extend(held.into_iter().map(|card| format!("  {}", card_line(card))));
    }
    if text.is_empty() {
        pick("The board is empty.", "Le tableau est vide.").to_owned()
    } else {
        text.join("\n")
    }
}
