//! `wzdr ops …` and `wzdr events`: the operations pages and the time line, as lines a person reads
//! (plan I4 §13.2). Each is the route's body under `--json`.

use clap::{Args, Subcommand};
use serde::de::DeserializeOwned;
use serde_json::Value;
use wzdr_core::ops::{
    CheckState, Consumption, Diagnostic, Incident, IncidentKind, Incidents, Performance, Stats,
    UsageSum,
};

use super::{Context, each, encoded, field, instant, plain};
use crate::client::CliError;

/// Events a page of the time line holds.
const TIMELINE_PAGE: usize = 100;

#[derive(Subcommand)]
pub enum OpsCommand {
    /// Each harness: what it can do, the roles that run on it, its quota windows
    Harnesses,
    /// What is wrong now, and the runs that failed in the last seven days
    Incidents,
    /// Tokens and cost of the runs of a period
    Consumption {
        /// Days back from now: 1, 7 or 30 (default: 7)
        #[arg(long)]
        days: Option<u32>,
    },
    /// How long the cards and the waits take over a period
    Performance {
        /// Days back from now: 7, 30 or 90 (default: 30)
        #[arg(long)]
        days: Option<u32>,
    },
    /// The server's own checks; exits 1 when one is failing
    Diagnostic,
}

#[derive(Args)]
pub struct EventsArgs {
    /// A kind (`card.moved`), or a family written with its dot (`run.`)
    #[arg(long)]
    kind: Option<String>,
    /// Only the events of this card
    #[arg(long)]
    card: Option<i64>,
    /// Only the events of this project (its slug)
    #[arg(long)]
    project: Option<String>,
    /// Only the events of this actor (`user`, `lead`, `system`, `worker-1`…)
    #[arg(long)]
    actor: Option<String>,
    /// Only the events before this one (its number): the page before
    #[arg(long)]
    before: Option<i64>,
    /// How many events at most (default: 100)
    #[arg(long)]
    limit: Option<usize>,
}

pub fn run(context: &Context, command: OpsCommand) -> Result<(), CliError> {
    match command {
        OpsCommand::Harnesses => {
            context.get("/api/ops/harnesses", &|sheets| each(sheets, "No harness.", sheet))
        }
        OpsCommand::Incidents => {
            context.get("/api/ops/incidents", &|page| typed(page, incidents_text))
        }
        OpsCommand::Consumption { days } => {
            let path = with_days("/api/ops/consumption", days);
            context.get(&path, &|page| typed(page, consumption_text))
        }
        OpsCommand::Performance { days } => {
            let path = with_days("/api/ops/performance", days);
            context.get(&path, &|page| typed(page, performance_text))
        }
        OpsCommand::Diagnostic => diagnostic(context),
    }
}

fn with_days(path: &str, days: Option<u32>) -> String {
    days.map(|n| format!("{path}?days={n}")).unwrap_or_else(|| path.to_owned())
}

/// The body as the type the route answers, for the sentences the core holds; the body as it came
/// when it is not that (a newer server), rather than nothing.
fn typed<T: DeserializeOwned>(body: &Value, text: impl Fn(&T) -> String) -> String {
    match serde_json::from_value::<T>(body.clone()) {
        Ok(page) => text(&page),
        Err(_) => body.to_string(),
    }
}

// ---- harnesses

fn sheet(harness: &Value) -> String {
    let state = if harness["available"] == true { "available" } else { "unavailable" };
    let mut head = format!("{} · {state}", field(harness, "id"));
    if !harness["version"].is_null() {
        head.push_str(&format!(" · {}", field(harness, "version")));
    }
    let mut lines = vec![head];
    lines.push(format!("  {}", field(harness, "detail")));
    let yes = |name: &str| if harness[name] == true { "yes" } else { "no" };
    lines.push(format!(
        "  steer: {} · resume: {} · quota reading: {}",
        field(harness, "steer"),
        yes("resume"),
        yes("usage")
    ));
    if !harness["login"].is_null() {
        lines.push(format!("  login: {}", field(harness, "login")));
    }
    let roles: Vec<String> = harness["roles"].as_array().into_iter().flatten().map(plain).collect();
    lines.push(match roles.is_empty() {
        true => "  roles: none".to_owned(),
        false => format!("  roles: {}", roles.join(", ")),
    });
    if !harness["suspension"].is_null() {
        let held = &harness["suspension"];
        lines.push(format!(
            "  held since {}: {}, next trial {}",
            instant(&held["since"]),
            field(held, "cause"),
            instant(&held["next_trial_at"])
        ));
    }
    for window in harness["windows"].as_array().into_iter().flatten() {
        lines.push(format!("  {}", window_line(window)));
    }
    lines.join("\n")
}

/// One window: its name, the share used when told, when it resets, and when it was read.
fn window_line(window: &Value) -> String {
    let name = match window["label"].as_str() {
        Some(label) => format!("{} ({label})", field(window, "name")),
        None => field(window, "name"),
    };
    let used = match window["used"].as_f64() {
        Some(share) => format!("{:.0}% used", share * 100.0),
        None => "share not told".to_owned(),
    };
    let mut line = format!("window {name}: {used}");
    if !window["status"].is_null() {
        line.push_str(&format!(" · {}", field(window, "status")));
    }
    if !window["reset_at"].is_null() {
        line.push_str(&format!(" · resets {}", instant(&window["reset_at"])));
    }
    line.push_str(&format!(" · read {}", instant(&window["read_at"])));
    line
}

// ---- incidents

fn incidents_text(page: &Incidents) -> String {
    let mut lines = Vec::new();
    if page.open.is_empty() {
        lines.push("no incident".to_owned());
    } else {
        lines.push(format!("{} open", page.open.len()));
        lines.extend(page.open.iter().map(incident_text));
    }
    if !page.recent.is_empty() {
        lines.push(String::new());
        lines.push("failed in the last seven days:".to_owned());
        for run in &page.recent {
            let cause = run.cause.map_or(String::new(), |c| format!(" · {}", c.sentence()));
            let ended = run
                .ended_at
                .map_or(String::new(), |at| format!(" · {}", instant(&Value::from(at))));
            lines.push(format!("  run {} · card #{}{ended}{cause}", run.id, run.card));
        }
    }
    lines.join("\n")
}

/// What is wrong, since when, and what lifts it.
fn incident_text(incident: &Incident) -> String {
    let harness = incident.harness.clone().unwrap_or_default();
    let card = incident.card.map(|id| id.to_string()).unwrap_or_default();
    let (what, lifts) = match incident.kind {
        IncidentKind::RunFailed => (
            incident.cause.map_or("a run failed".into(), |c| c.sentence().to_owned()),
            format!("`wzdr card relaunch {card}`, once what went wrong is mended"),
        ),
        IncidentKind::ReworkCap => (
            "the card was sent back as many times as it may be".to_owned(),
            format!("`wzdr card relaunch {card}`"),
        ),
        IncidentKind::ProjectNotReady => (
            incident.detail.clone().unwrap_or_else(|| "the repository does not open".into()),
            "mending the repository: the cards of the project start again".to_owned(),
        ),
        IncidentKind::HarnessUnavailable => (
            incident.detail.clone().unwrap_or_else(|| "the harness is not available".into()),
            format!("installing and logging in the harness (`wzdr harness login {harness}`)"),
        ),
        IncidentKind::LimitReached => (
            "the harness reached its usage limit".to_owned(),
            match incident.until {
                Some(at) => format!("the limit resetting, expected {}", instant(&Value::from(at))),
                None => format!("`wzdr harness resume {harness}` when the limit is over"),
            },
        ),
        IncidentKind::HarnessSuspended => (
            incident.cause.map_or("the harness is held".into(), |c| c.sentence().to_owned()),
            match incident.until {
                Some(at) => format!(
                    "the next trial, {} (or `wzdr harness resume {harness}`)",
                    instant(&Value::from(at))
                ),
                None => format!("`wzdr harness resume {harness}`"),
            },
        ),
        IncidentKind::SandboxUnavailable => (
            incident.detail.clone().unwrap_or_else(|| "the sandbox does not run".into()),
            "a sandbox that passes its self-test (`wzdr doctor`)".to_owned(),
        ),
    };
    let kind = serde_json::to_value(incident.kind).map(|v| plain(&v)).unwrap_or_default();
    let mut who = String::new();
    if !harness.is_empty() {
        who.push_str(&format!(" · {harness}"));
    }
    if !card.is_empty() {
        who.push_str(&format!(" · card #{card}"));
    }
    let since = incident
        .since
        .map_or(String::new(), |at| format!(" · since {}", instant(&Value::from(at))));
    format!("{kind}{who}{since}\n  {}\n  lifts with: {lifts}", one_line(&what))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- consumption

/// Tokens, and a cost that says what it does not know: « unknown », « at least ».
fn usage_text(sum: &UsageSum) -> String {
    let cost = match (sum.cost_usd, sum.runs_without_cost) {
        (None, _) => "cost unknown".to_owned(),
        (Some(usd), 0) => format!("${usd:.4}"),
        (Some(usd), missing) => format!("at least ${usd:.4} ({missing} runs gave none)"),
    };
    format!(
        "{} runs · in {} · out {} · cache read {} · cache write {} · {cost}",
        sum.runs,
        sum.input_tokens,
        sum.output_tokens,
        sum.cache_read_tokens,
        sum.cache_write_tokens
    )
}

fn consumption_text(page: &Consumption) -> String {
    let mut lines =
        vec![format!("{} to {}", instant(&Value::from(page.from)), instant(&Value::from(page.to)))];
    if page.harnesses.is_empty() {
        lines.push("no run in this period".to_owned());
    }
    for harness in &page.harnesses {
        lines.push(format!("{}: {}", harness.harness, usage_text(&harness.total)));
        for window in &harness.windows {
            let window = serde_json::to_value(window).unwrap_or(Value::Null);
            lines.push(format!("  {}", window_line(&window)));
        }
    }
    for row in &page.rows {
        let role = row.role.as_deref().unwrap_or("no role");
        let day = instant(&Value::from(row.day));
        let day = day.split(' ').next().unwrap_or_default();
        lines.push(format!("  {day} · {} · {role}: {}", row.harness, usage_text(&row.sum)));
    }
    if page.truncated {
        lines.push("the read was cut: only the newest runs are counted".to_owned());
    }
    lines.join("\n")
}

// ---- performance

fn span(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min {} s", secs / 60, secs % 60),
        3600..86_400 => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
        _ => format!("{} d {} h", secs / 86_400, secs % 86_400 / 3600),
    }
}

fn stats_text(name: &str, stats: &Stats) -> String {
    match (stats.median_secs, stats.p90_secs, stats.max_secs) {
        (Some(median), Some(p90), Some(max)) => format!(
            "{name}: {} · median {} · ninth decile {} · longest {}",
            stats.count,
            span(median),
            span(p90),
            span(max)
        ),
        _ => format!("{name}: none"),
    }
}

fn performance_text(page: &Performance) -> String {
    let mut lines =
        vec![format!("{} to {}", instant(&Value::from(page.from)), instant(&Value::from(page.to)))];
    for (name, stats) in [
        ("cycle (first work run to merge)", &page.cycle),
        ("wait for a review", &page.review_wait),
        ("wait for the user's validation", &page.validation_wait),
        ("wait for the merge", &page.merge_wait),
        ("wait for an answer", &page.answer_wait),
    ] {
        lines.push(stats_text(name, stats));
    }
    for group in &page.runs {
        let kind = serde_json::to_value(group.kind).map(|v| plain(&v)).unwrap_or_default();
        let who = [group.harness.as_deref(), group.role.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("/");
        lines.push(stats_text(&format!("runs · {kind} · {who}"), &group.stats));
    }
    let merged: u32 = page.merged_per_day.iter().map(|d| d.count).sum();
    lines.push(format!("cards merged: {merged} over {} days", page.merged_per_day.len()));
    if page.truncated {
        lines.push("the read was cut: only the newest are counted".to_owned());
    }
    lines.join("\n")
}

// ---- diagnostic

fn check_text(check: &wzdr_core::ops::Check) -> String {
    let state = match check.state {
        CheckState::Ok => "ok",
        CheckState::Warning => "warning",
        CheckState::Failing => "failing",
    };
    let mut line = format!("{state:<8}{:<22}{}", check.id, one_line(&check.detail));
    if let Some(fix) = &check.fix {
        line.push_str(&format!("\n{:<8}fix: {fix}", ""));
    }
    line
}

fn diagnostic(context: &Context) -> Result<(), CliError> {
    let body = context.client()?.get_raw("/api/ops/diagnostic")?;
    context.out.body(&body, &|page| typed(page, |d: &Diagnostic| each_check(d)))?;
    let page: Diagnostic = serde_json::from_str(&body)
        .map_err(|e| CliError::Usage(format!("the server's answer is not a diagnostic: {e}")))?;
    let failing = page.checks.iter().filter(|c| c.state == CheckState::Failing).count();
    match failing {
        0 => Ok(()),
        n => Err(CliError::refused(format!("{n} check(s) failing"))),
    }
}

fn each_check(page: &Diagnostic) -> String {
    page.checks.iter().map(check_text).collect::<Vec<_>>().join("\n")
}

// ---- the time line

pub fn events(context: &Context, args: &EventsArgs) -> Result<(), CliError> {
    let limit = args.limit.unwrap_or(TIMELINE_PAGE);
    let mut query = vec![];
    if let Some(kind) = &args.kind {
        query.push(format!("kind={}", encoded(kind)));
    }
    if let Some(card) = args.card {
        query.push(format!("card={card}"));
    }
    if let Some(project) = &args.project {
        query.push(format!("project={}", encoded(project)));
    }
    if let Some(actor) = &args.actor {
        query.push(format!("actor={}", encoded(actor)));
    }
    if let Some(before) = args.before {
        query.push(format!("before={before}"));
    }
    // A filter reads backwards, newest first; with none, the last of the journal comes oldest first.
    let filtered = !query.is_empty();
    query.push(match filtered {
        true => format!("limit={limit}"),
        false => format!("tail={limit}"),
    });
    let path = format!("/api/events?{}", query.join("&"));
    let body = context.client()?.get_raw(&path)?;
    if context.out.json {
        context.out.line(body.trim_end());
        return Ok(());
    }
    let mut list: Vec<Value> = serde_json::from_str(&body)
        .map_err(|e| CliError::Usage(format!("the server's answer is not a list: {e}")))?;
    // Newest last, as a log reads.
    if filtered {
        list.reverse();
    }
    let text = match list.is_empty() {
        true => "No event.".to_owned(),
        false => list.iter().map(event_line).collect::<Vec<_>>().join("\n"),
    };
    context.out.line(&text);
    Ok(())
}

fn event_line(event: &Value) -> String {
    let mut line = format!(
        "{} · {} · {} · {}",
        field(event, "id"),
        instant(&event["at"]),
        field(event, "actor"),
        field(event, "kind")
    );
    if !event["card_id"].is_null() {
        line.push_str(&format!(" · card #{}", field(event, "card_id")));
    }
    if !event["run_id"].is_null() {
        line.push_str(&format!(" · run {}", field(event, "run_id")));
    }
    if !event["data"].is_null() && event["data"] != serde_json::json!({}) {
        line.push_str(&format!(" · {}", event["data"]));
    }
    line
}
