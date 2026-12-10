//! `wzdr request …`: what somebody waits for from the user.

use clap::Subcommand;
use serde_json::{Value, json};

use super::{Context, each, field, text_or_stdin};
use crate::client::CliError;

#[derive(Subcommand)]
pub enum RequestCommand {
    /// Ask the user something, from a card
    Ask {
        /// The card's number
        card: i64,
        /// The question, or `-` to read it from standard input
        #[arg(allow_hyphen_values = true)]
        text: String,
        /// What is waited for: no default
        #[arg(long, value_parser = ["decision", "trial", "validation"])]
        kind: String,
        /// One answer to choose from; a decision has 2 to 5
        #[arg(long, value_name = "LABEL")]
        option: Vec<String>,
        /// Freeze the card until the answer
        #[arg(long)]
        freeze: bool,
    },
    /// Answer a request (the user)
    Answer {
        /// The request's number
        id: i64,
        /// The place of a chosen answer, counted from 0; may be given again
        #[arg(long, value_name = "N")]
        option: Vec<usize>,
        /// Words of one's own; `-` reads standard input
        #[arg(short = 'm', long, value_name = "TEXT")]
        message: Option<String>,
    },
    /// Take a request back
    Withdraw {
        /// The request's number
        id: i64,
    },
    /// The requests, oldest first
    List {
        /// Only those still waiting
        #[arg(long)]
        open: bool,
    },
}

pub fn run(context: &Context, command: RequestCommand) -> Result<(), CliError> {
    match command {
        RequestCommand::Ask { card, text, kind, option, freeze } => {
            let body = json!({
                "kind": kind,
                "text": text_or_stdin(&text)?,
                "options": option,
                "freeze": freeze,
            });
            context.send("POST", &format!("/api/cards/{card}/requests"), &body, &line)
        }
        RequestCommand::Answer { id, option, message } => {
            let mut body = json!({"options": option});
            if let Some(message) = message {
                body["text"] = json!(text_or_stdin(&message)?);
            }
            context.send("POST", &format!("/api/requests/{id}/answer"), &body, &line)
        }
        RequestCommand::Withdraw { id } => {
            context.send("POST", &format!("/api/requests/{id}/withdraw"), &json!({}), &line)
        }
        RequestCommand::List { open } => {
            let path = if open { "/api/requests?open=true" } else { "/api/requests" };
            context.get(path, &|requests| each(requests, "No request.", line))
        }
    }
}

fn line(request: &Value) -> String {
    let state = if !request["answered_at"].is_null() {
        "answered"
    } else if !request["withdrawn_at"].is_null() {
        "withdrawn"
    } else {
        "open"
    };
    let mut text = format!(
        "request {} · card #{} · {} by {} · {state}\n  {}",
        field(request, "id"),
        field(request, "card_id"),
        field(request, "kind"),
        field(request, "asked_by"),
        field(request, "text")
    );
    for (place, option) in request["options"].as_array().into_iter().flatten().enumerate() {
        text.push_str(&format!("\n  {place}. {}", option.as_str().unwrap_or_default()));
    }
    let answer = &request["answer"];
    if !answer.is_null() {
        let chosen: Vec<String> =
            answer["options"].as_array().into_iter().flatten().map(Value::to_string).collect();
        text.push_str(&format!("\n  → {} {}", chosen.join(", "), field(answer, "text")));
    }
    text
}
