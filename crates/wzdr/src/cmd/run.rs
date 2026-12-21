//! `wzdr runs` and `wzdr run …`.

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use super::{Context, each, field, fields, instant, plain, text_or_stdin};
use crate::client::CliError;

#[derive(Args)]
pub struct RunsArgs {
    /// Only those still running
    #[arg(long)]
    active: bool,
}

#[derive(Subcommand)]
pub enum RunCommand {
    /// One run
    Show {
        /// The run's number
        id: i64,
    },
    /// The last lines of a run's log
    Log {
        /// The run's number
        id: i64,
        /// How many lines (default: 200)
        #[arg(long, value_name = "LINES")]
        tail: Option<usize>,
    },
    /// Stop a run
    Stop {
        /// The run's number
        id: i64,
    },
    /// Write to a running agent, and keep the words on its card
    Message {
        /// The run's number
        id: i64,
        /// The text, or `-` to read it from standard input
        #[arg(allow_hyphen_values = true)]
        text: String,
    },
}

pub fn list(context: &Context, args: &RunsArgs) -> Result<(), CliError> {
    let path = if args.active { "/api/runs?active=true" } else { "/api/runs" };
    context.get(path, &|runs| each(runs, "No run.", line))
}

pub fn run(context: &Context, command: RunCommand) -> Result<(), CliError> {
    match command {
        RunCommand::Show { id } => context.get(&format!("/api/runs/{id}"), &|run| {
            let names = [
                "session",
                "resumed_from",
                "sandboxed",
                "started_at",
                "ended_at",
                "outcome",
                "cause",
                "note",
                "head_sha",
            ];
            format!("{}\n{}", line(run), fields(run, &names))
        }),
        RunCommand::Log { id, tail } => {
            let query = tail.map(|n| format!("?tail={n}")).unwrap_or_default();
            context.get(&format!("/api/runs/{id}/log{query}"), &|lines| each(lines, "", plain))
        }
        RunCommand::Stop { id } => {
            context.send("POST", &format!("/api/runs/{id}/stop"), &json!({}), &|_| {
                format!("Run {id} is told to stop.")
            })
        }
        RunCommand::Message { id, text } => {
            let body = json!({"text": text_or_stdin(&text)?});
            context.send("POST", &format!("/api/runs/{id}/messages"), &body, &|answer| {
                format!("Run {id}: {}", fate(answer))
            })
        }
    }
}

fn line(run: &Value) -> String {
    let who = match run["role"].is_null() {
        true => "the merge queue".to_owned(),
        false => format!("{}-{}", field(run, "role"), field(run, "instance")),
    };
    let state = match run["ended_at"].is_null() {
        true => "running".to_owned(),
        false => format!("{} ({})", field(run, "outcome"), field(run, "cause")),
    };
    let mut line = format!(
        "run {} · card #{} · {} by {who} · {} · {state}",
        field(run, "id"),
        field(run, "card_id"),
        field(run, "kind"),
        instant(&run["started_at"])
    );
    if run["sandboxed"] == false {
        line.push_str(" · unsandboxed");
    }
    line
}

/// What became of a message, in the three words of the plan (§9.2): the server's `delivery`.
/// An answer from a server that does not say it (`delivered` alone) is read as it was.
fn fate(answer: &Value) -> &'static str {
    match answer["delivery"].as_str() {
        Some("written") => "written to the session",
        Some("queued") => "queued: the session takes it at its next step",
        Some(_) => "not delivered: kept as a comment",
        None if answer["delivered"] == true => "written to the session",
        None => "not delivered: kept as a comment",
    }
}
