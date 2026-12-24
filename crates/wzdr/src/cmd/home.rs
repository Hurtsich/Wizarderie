//! `wzdr awaiting` and `wzdr logbook`: what the home page shows, as lines.

use crate::text::{french, pick, tr};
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
        Ok(home) => home::lines_in(&home, french()).join("\n"),
        Err(e) => tr!(
            "the server's answer is not a home page: {e}",
            "la réponse du serveur n'est pas une page d'accueil : {e}"
        ),
    })
}

pub fn logbook(context: &Context, args: &LogbookArgs) -> Result<(), CliError> {
    let path = match args.hours {
        Some(hours) => format!("/api/logbook?hours={hours}"),
        None => "/api/logbook".to_owned(),
    };
    context.get(&path, &|book| match serde_json::from_value::<Logbook>(book.clone()) {
        Ok(book) => lines(&book).join("\n"),
        Err(e) => tr!(
            "the server's answer is not a logbook: {e}",
            "la réponse du serveur n'est pas un journal de bord : {e}"
        ),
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
            (Some(end), Some(outcome)) => {
                let outcome = serde_json::to_value(outcome)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let until = when(end);
                tr!("until {until} ({outcome})", "jusqu'à {until} ({outcome})")
            }
            _ => tr!("still running", "tourne encore"),
        };
        let kind = serde_json::to_value(span.kind).ok().and_then(|v| v.as_str().map(str::to_owned));
        rows.push((
            span.start,
            tr!(
                "{} {} run {} on card {}, {end}",
                "{} {} exécution {} sur la carte {}, {end}",
                when(span.start),
                span.who,
                kind.unwrap_or_default(),
                span.card
            ),
        ));
    }
    for mark in &book.marks {
        let what = match mark.kind {
            MarkKind::Asked => pick("a request was asked", "une demande a été posée"),
            MarkKind::Answered => pick("a request was answered", "une demande a eu sa réponse"),
            MarkKind::Validated => pick("a card was validated", "une carte a été validée"),
            MarkKind::Merged => pick("a card was merged", "une carte a été fusionnée"),
            MarkKind::Returned => {
                pick("a card was returned by the merge", "une carte a été renvoyée par la fusion")
            }
        };
        let card = mark.card.map(|id| tr!(" (card {id})", " (carte {id})")).unwrap_or_default();
        rows.push((
            mark.at,
            tr!("{} {what}{card}, by {}", "{} {what}{card}, par {}", when(mark.at), mark.actor),
        ));
    }
    rows.sort_by_key(|(at, _)| *at);
    let mut out: Vec<String> = rows.into_iter().map(|(_, line)| line).collect();
    if out.is_empty() {
        out.push(tr!("nothing happened in this window", "rien ne s'est passé dans cette fenêtre"));
    }
    if book.truncated {
        out.push(tr!(
            "the window held more than it shows: the oldest were dropped",
            "la fenêtre contenait plus qu'elle ne montre : les plus anciens sont omis"
        ));
    }
    out
}
