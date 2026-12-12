//! `wzdr awaiting` and `wzdr logbook`: what the home page shows, as lines.

use clap::Args;
use serde_json::Value;
use wzdr_core::home::{self, Home};
use wzdr_core::logbook::{Logbook, MarkKind};

use super::{Context, instant};
use crate::client::CliError;

#[derive(Args)]
pub struct LogbookArgs {
    /// The window, in hours: 12, 24 or 72 (default 24)
    #[arg(long, value_name = "HOURS")]
    hours: Option<u32>,
}

/// What waits for the user: the very lines the home page's projection gives.
pub fn awaiting(context: &Context) -> Result<(), CliError> {
    context.get("/api/home", &|home| match serde_json::from_value::<Home>(home.clone()) {
        Ok(home) => home::lines(&home).join("\n"),
        Err(e) => format!("the server's answer is not a home page: {e}"),
    })
}

pub fn logbook(context: &Context, args: &LogbookArgs) -> Result<(), CliError> {
    let path = match args.hours {
        Some(hours) => format!("/api/logbook?hours={hours}"),
        None => "/api/logbook".to_owned(),
    };
    context.get(&path, &|book| match serde_json::from_value::<Logbook>(book.clone()) {
        Ok(book) => lines(&book).join("\n"),
        Err(e) => format!("the server's answer is not a logbook: {e}"),
    })
}

fn when(at: i64) -> String {
    instant(&Value::from(at))
}

/// The window as lines, oldest first: a run is one line at its start, a mark at its instant.
fn lines(book: &Logbook) -> Vec<String> {
    let mut rows: Vec<(i64, String)> = Vec::new();
    for span in &book.spans {
        let end = match (span.end, span.outcome) {
            (Some(end), Some(outcome)) => format!(
                "until {} ({})",
                when(end),
                serde_json::to_value(outcome)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default()
            ),
            _ => "still running".to_owned(),
        };
        let kind = serde_json::to_value(span.kind).ok().and_then(|v| v.as_str().map(str::to_owned));
        rows.push((
            span.start,
            format!(
                "{} {} run {} on card {}, {end}",
                when(span.start),
                span.who,
                kind.unwrap_or_default(),
                span.card
            ),
        ));
    }
    for mark in &book.marks {
        let what = match mark.kind {
            MarkKind::Asked => "a request was asked",
            MarkKind::Answered => "a request was answered",
            MarkKind::Validated => "a card was validated",
            MarkKind::Merged => "a card was merged",
            MarkKind::Returned => "a card was returned by the merge",
        };
        let card = mark.card.map(|id| format!(" (card {id})")).unwrap_or_default();
        rows.push((mark.at, format!("{} {what}{card}, by {}", when(mark.at), mark.actor)));
    }
    rows.sort_by_key(|(at, _)| *at);
    let mut out: Vec<String> = rows.into_iter().map(|(_, line)| line).collect();
    if out.is_empty() {
        out.push("nothing happened in this window".into());
    }
    if book.truncated {
        out.push("the window held more than it shows: the oldest were dropped".into());
    }
    out
}
