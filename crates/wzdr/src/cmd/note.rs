//! `wzdr note …`: the user's notepad (the user and the lead).

use crate::text::{pick, tr};
use clap::Subcommand;
use serde_json::{Value, json};

use super::{Context, card_line, field, instant, text_or_stdin};
use crate::client::CliError;

#[derive(Subcommand)]
pub enum NoteCommand {
    /// Add a note; `-` reads standard input
    Add {
        #[arg(allow_hyphen_values = true)]
        text: String,
    },
    /// The open notes, newest first
    List {
        /// The closed ones too
        #[arg(long)]
        all: bool,
    },
    /// Make a card of the backlog of a note
    Card {
        /// The note's number
        id: i64,
        /// The project's slug
        #[arg(long)]
        project: String,
        /// The card's title (default: the note's first line)
        #[arg(long, allow_hyphen_values = true)]
        title: Option<String>,
    },
    /// Discard a note
    Discard {
        /// The note's number
        id: i64,
    },
}

pub fn run(context: &Context, command: NoteCommand) -> Result<(), CliError> {
    match command {
        NoteCommand::Add { text } => {
            let body = json!({"text": text_or_stdin(&text)?});
            context.send("POST", "/api/notes", &body, &line)
        }
        NoteCommand::List { all } => {
            let path = if all { "/api/notes" } else { "/api/notes?open=true" };
            context.get(path, &|notes| super::each(notes, pick("no note", "aucune note"), line))
        }
        NoteCommand::Card { id, project, title } => {
            let body = json!({"project": project, "title": title});
            context.send("POST", &format!("/api/notes/{id}/card"), &body, &card_line)
        }
        NoteCommand::Discard { id } => {
            context.send("POST", &format!("/api/notes/{id}/discard"), &json!({}), &line)
        }
    }
}

/// The first line of the note, its number and its state.
fn line(note: &Value) -> String {
    let text = field(note, "text");
    let first = text.lines().next().unwrap_or_default();
    let state = match (&note["card_id"], &note["closed_at"]) {
        (Value::Null, Value::Null) => tr!("open", "ouverte"),
        (Value::Null, closed) => tr!("discarded {}", "jetée {}", instant(closed)),
        (card, _) => tr!("card #{}", "carte #{}", super::plain(card)),
    };
    format!("note {} [{state}] {first}", field(note, "id"))
}
