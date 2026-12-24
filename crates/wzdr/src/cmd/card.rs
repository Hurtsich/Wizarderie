//! `wzdr card …` and `wzdr why`.

use crate::text::{french, pick, tr};
use clap::{Args, Subcommand};
use serde_json::{Map, Value, json};
use wzdr_core::snapshot::Why;

use super::{Context, card_line, each, encoded, field, fields, instant, project, text_or_stdin};
use crate::client::CliError;

const COLUMNS: [&str; 5] = ["backlog", "todo", "in_progress", "review", "done"];
const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];

#[derive(Subcommand)]
pub enum CardCommand {
    /// Create a card
    Create(CreateArgs),
    /// A card, its comments and why it moves or not
    Show {
        /// The card's number
        id: i64,
    },
    /// Change the fields of a card
    Edit(EditArgs),
    /// Assign a card to oneself and put it in progress
    Take {
        /// The card's number
        id: i64,
    },
    /// Move a card to a column; moving to `done` validates it
    Move {
        /// The card's number
        id: i64,
        #[arg(value_parser = COLUMNS)]
        column: String,
    },
    /// Add a comment to a card
    Comment {
        /// The card's number
        id: i64,
        /// The text, or `-` to read it from standard input
        #[arg(allow_hyphen_values = true)]
        text: String,
    },
    /// The comments of a card, oldest first
    Comments {
        /// The card's number
        id: i64,
    },
    /// Give a verdict on a card in review
    Review {
        /// The card's number
        id: i64,
        #[arg(value_parser = ["approve", "changes"])]
        verdict: String,
        /// What was checked, or what to change; `-` reads standard input
        #[arg(short = 'm', long, value_name = "TEXT")]
        message: Option<String>,
    },
    /// Hold a card until something happens
    Freeze {
        /// The card's number
        id: i64,
        /// Why it waits; `-` reads standard input
        #[arg(short = 'm', long, value_name = "REASON")]
        message: String,
        /// Thaw once this card is merged; may be given again
        #[arg(long, value_name = "ID")]
        until_card: Vec<i64>,
        /// Thaw once this request is answered
        #[arg(long, value_name = "ID")]
        until_request: Option<i64>,
    },
    /// Thaw a card by hand
    Unfreeze {
        /// The card's number
        id: i64,
    },
    /// Give a card another try
    Relaunch {
        /// The card's number
        id: i64,
    },
    /// Take a card off the board
    Archive {
        /// The card's number
        id: i64,
    },
    /// Suggest a card, for the lead or the user to accept
    Propose {
        title: String,
        /// What was seen, and where; `-` reads standard input
        #[arg(short = 'd', long, value_name = "TEXT")]
        description: Option<String>,
    },
    /// Accept or dismiss a proposed card
    Triage {
        /// The card's number
        id: i64,
        #[arg(value_parser = ["accept", "dismiss"])]
        decision: String,
        /// A word to its author; `-` reads standard input
        #[arg(short = 'm', long, value_name = "TEXT")]
        message: Option<String>,
    },
}

#[derive(Args)]
pub struct CreateArgs {
    title: String,
    /// What is to be done; `-` reads standard input
    #[arg(short = 'd', long, value_name = "TEXT")]
    description: Option<String>,
    /// The project (default: the one of the current folder, or the only one)
    #[arg(long, value_name = "SLUG")]
    project: Option<String>,
    /// The card this one is a part of
    #[arg(long, value_name = "ID")]
    parent: Option<i64>,
    /// The repository more of the project it is on (default: its parent's, else the one of the
    /// current folder, else the project's own); an empty name is the project's own
    #[arg(long, value_name = "NAME")]
    repo: Option<String>,
    /// Who works on it: a role, `user` or `lead`
    #[arg(long, value_name = "NAME")]
    assignee: Option<String>,
    /// Who reviews it: a role, `user` or `lead`
    #[arg(long, value_name = "NAME")]
    reviewer: Option<String>,
    #[arg(long, value_parser = PRIORITIES)]
    priority: Option<String>,
    /// The column it is born in (default: `backlog`)
    #[arg(long, value_parser = COLUMNS)]
    status: Option<String>,
}

#[derive(Args)]
pub struct EditArgs {
    /// The card's number
    id: i64,
    #[arg(long)]
    title: Option<String>,
    /// `-` reads standard input
    #[arg(short = 'd', long, value_name = "TEXT")]
    description: Option<String>,
    #[arg(long, value_parser = PRIORITIES)]
    priority: Option<String>,
    /// An empty name clears it
    #[arg(long, value_name = "NAME")]
    assignee: Option<String>,
    /// An empty name clears it
    #[arg(long, value_name = "NAME")]
    reviewer: Option<String>,
    /// 0 clears it
    #[arg(long, value_name = "ID")]
    parent: Option<i64>,
    /// The repository more of the project, before the card has run; an empty name is the project's own
    #[arg(long, value_name = "NAME")]
    repo: Option<String>,
}

pub fn run(context: &Context, command: CardCommand) -> Result<(), CliError> {
    match command {
        CardCommand::Create(args) => create(context, args),
        CardCommand::Show { id } => show(context, id),
        CardCommand::Edit(args) => edit(context, args),
        CardCommand::Take { id } => act(context, id, "take", &json!({})),
        CardCommand::Move { id, column } => act(context, id, "move", &json!({"to": column})),
        CardCommand::Comment { id, text } => {
            let body = json!({"body": text_or_stdin(&text)?});
            context.send("POST", &format!("/api/cards/{id}/comments"), &body, &|comment| {
                let comment = field(comment, "id");
                tr!(
                    "Comment {comment} added to card #{id}.",
                    "Commentaire {comment} ajouté à la carte #{id}."
                )
            })
        }
        CardCommand::Comments { id } => {
            context.get(&format!("/api/cards/{id}/comments"), &comments)
        }
        CardCommand::Review { id, verdict, message } => {
            let mut body = json!({"verdict": verdict});
            if let Some(message) = message {
                body["comment"] = json!(text_or_stdin(&message)?);
            }
            act(context, id, "review", &body)
        }
        CardCommand::Freeze { id, message, until_card, until_request } => {
            let body = json!({
                "reason": text_or_stdin(&message)?,
                "until_cards": until_card,
                "until_request": until_request,
            });
            act(context, id, "freeze", &body)
        }
        CardCommand::Unfreeze { id } => act(context, id, "unfreeze", &json!({})),
        CardCommand::Relaunch { id } => act(context, id, "relaunch", &json!({})),
        CardCommand::Archive { id } => act(context, id, "archive", &json!({})),
        CardCommand::Propose { title, description } => {
            let slug = project::current(context)?;
            let mut body = json!({"project": slug, "title": title});
            body["proposal"] = json!(true);
            if let Some(repo) = project::repo_here(context, &slug)? {
                body["repo"] = json!(repo);
            }
            if let Some(description) = description {
                body["description"] = json!(text_or_stdin(&description)?);
            }
            context.send("POST", "/api/cards", &body, &|card| {
                let card = field(card, "id");
                tr!("Proposed as card #{card}.", "Proposée sous la carte #{card}.")
            })
        }
        CardCommand::Triage { id, decision, message } => {
            let mut body = json!({"accept": decision == "accept"});
            if let Some(message) = message {
                body["note"] = json!(text_or_stdin(&message)?);
            }
            act(context, id, "proposal", &body)
        }
    }
}

/// One of the `POST /api/cards/{id}/<what>` routes, which all answer with the card.
fn act(context: &Context, id: i64, what: &str, body: &Value) -> Result<(), CliError> {
    context.send("POST", &format!("/api/cards/{id}/{}", encoded(what)), body, &card_line)
}

fn put(body: &mut Map<String, Value>, name: &str, value: Option<impl Into<Value>>) {
    if let Some(value) = value {
        body.insert(name.to_owned(), value.into());
    }
}

fn create(context: &Context, args: CreateArgs) -> Result<(), CliError> {
    let slug = match args.project {
        Some(slug) => slug,
        None => project::current(context)?,
    };
    let description = args.description.as_deref().map(text_or_stdin).transpose()?;
    let mut body = Map::new();
    put(&mut body, "project", Some(slug.clone()));
    put(&mut body, "title", Some(args.title));
    put(&mut body, "description", description);
    put(&mut body, "parent_id", args.parent);
    // A card is on the repository named, else its parent's (the server's rule), else the one the
    // current folder is in: where an agent's worktree is.
    let repo = match (args.repo, args.parent) {
        (Some(name), _) => Some(name),
        (None, Some(_)) => None,
        (None, None) => project::repo_here(context, &slug)?,
    };
    put(&mut body, "repo", repo);
    put(&mut body, "assignee", args.assignee);
    put(&mut body, "reviewer", args.reviewer);
    put(&mut body, "priority", args.priority);
    put(&mut body, "status", args.status);
    context.send("POST", "/api/cards", &Value::Object(body), &card_line)
}

fn edit(context: &Context, args: EditArgs) -> Result<(), CliError> {
    let description = args.description.as_deref().map(text_or_stdin).transpose()?;
    let mut body = Map::new();
    put(&mut body, "title", args.title);
    put(&mut body, "description", description);
    put(&mut body, "priority", args.priority);
    put(&mut body, "assignee", args.assignee);
    put(&mut body, "reviewer", args.reviewer);
    put(&mut body, "parent_id", args.parent);
    put(&mut body, "repo", args.repo);
    if body.is_empty() {
        return Err(CliError::Usage(tr!(
            "nothing to change: give a field, as `--title`",
            "rien à changer : donnez un champ, comme `--title`"
        )));
    }
    let path = format!("/api/cards/{}", args.id);
    context.send("PATCH", &path, &Value::Object(body), &card_line)
}

/// With `--json`, the card as the API gives it; for a human, the comments and the reason too.
fn show(context: &Context, id: i64) -> Result<(), CliError> {
    let client = context.client()?;
    let raw = client.get_raw(&format!("/api/cards/{id}"))?;
    if context.out.json {
        return context.out.body(&raw, &card_line);
    }
    let comments_of = client.get(&format!("/api/cards/{id}/comments"))?;
    let why = client.get(&format!("/api/cards/{id}/why"))?;
    context.out.body(&raw, &|card| {
        let mut text = vec![card_line(card)];
        let facts = fields(card, &["parent_id", "returned_cause", "validated_by", "merged_sha"]);
        if !facts.is_empty() {
            text.push(facts);
        }
        if !card["frozen"].is_null() {
            let frozen = &card["frozen"];
            let (by, reason) = (field(frozen, "by"), field(frozen, "reason"));
            text.push(tr!("frozen by {by}: {reason}", "gelée par {by} : {reason}"));
        }
        if !card["running"].is_null() {
            let run = &card["running"];
            let (id, since) = (field(run, "id"), instant(&run["started_at"]));
            text.push(tr!("run {id} since {since}", "run {id} depuis {since}"));
        }
        for sub in card["sub_cards"].as_array().into_iter().flatten() {
            text.push(tr!("sub-card {}", "sous-carte {}", card_line(sub)));
        }
        if !field(card, "description").is_empty() {
            text.push(format!("\n{}", field(card, "description")));
        }
        text.push(format!("\n{}", comments(&comments_of)));
        text.push(format!("\n{}", why_sentence(&why, french())));
        text.join("\n")
    })
}

fn comments(list: &Value) -> String {
    each(list, pick("No comment.", "Aucun commentaire."), |comment| {
        format!(
            "— {}, {}\n{}",
            field(comment, "author"),
            instant(&comment["created_at"]),
            field(comment, "body")
        )
    })
}

pub fn why(context: &Context, id: i64) -> Result<(), CliError> {
    context.get(&format!("/api/cards/{id}/why"), &|why| why_sentence(why, french()))
}

/// The server writes its sentence in English and its instants in UTC: it is written again here from
/// the reason, in the reader's language and local time. A reason this binary does not know keeps the
/// server's sentence.
fn why_sentence(answer: &Value, french: bool) -> String {
    let Ok(why) = serde_json::from_value::<Why>(answer["why"].clone()) else {
        return field(answer, "sentence").to_owned();
    };
    let local = |at: i64| instant(&Value::from(at));
    if french { why.french_sentence_at(&local) } else { why.sentence_at(&local) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_this_binary_does_not_know_keeps_the_server_sentence() {
        let known = json!({"why": {"code": "paused"}, "sentence": "Waits: dispatching is paused."});
        assert_eq!(why_sentence(&known, true), "Attend : le lancement est en pause.");
        assert_eq!(why_sentence(&known, false), "Waits: dispatching is paused.");
        let newer = json!({"why": {"code": "newer"}, "sentence": "Waits: something new."});
        assert_eq!(why_sentence(&newer, true), "Waits: something new.");
    }
}
