//! `wzdr ops …` and `wzdr events`: the operations pages and the time line, as lines a person reads
//! (plan I4 §13.2). Each is the route's body under `--json`.

use crate::text::{french, pick, tr};
use clap::{Args, Subcommand};
use serde::de::DeserializeOwned;
use serde_json::Value;
use wzdr_core::model::EndCause;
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
        OpsCommand::Harnesses => context.get("/api/ops/harnesses", &|sheets| {
            each(sheets, pick("No harness.", "Aucun harnais."), sheet)
        }),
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
    let tz = super::local_tz_offset_minutes();
    match days {
        Some(n) => format!("{path}?days={n}&tz_offset={tz}"),
        None => format!("{path}?tz_offset={tz}"),
    }
}

/// The body as the type the route answers, for the sentences the core holds; the body as it came
/// when it is not that (a newer server), rather than nothing.
fn typed<T: DeserializeOwned>(body: &Value, text: impl Fn(&T) -> String) -> String {
    match serde_json::from_value::<T>(body.clone()) {
        Ok(page) => text(&page),
        Err(_) => body.to_string(),
    }
}

/// The span of time a page covers.
fn period(from: i64, to: i64) -> String {
    let (from, to) = (instant(&Value::from(from)), instant(&Value::from(to)));
    tr!("{from} to {to}", "du {from} au {to}")
}

// ---- harnesses

fn sheet(harness: &Value) -> String {
    let state = match harness["available"] == true {
        true => pick("available", "disponible"),
        false => pick("unavailable", "indisponible"),
    };
    let mut head = format!("{} · {state}", field(harness, "id"));
    if !harness["version"].is_null() {
        head.push_str(&format!(" · {}", field(harness, "version")));
    }
    let mut lines = vec![head];
    lines.push(format!("  {}", field(harness, "detail")));
    let yes =
        |name: &str| if harness[name] == true { pick("yes", "oui") } else { pick("no", "non") };
    lines.push(tr!(
        "  steer: {} · resume: {} · token count: {}",
        "  message en cours : {} · reprise : {} · comptage des jetons : {}",
        field(harness, "steer"),
        yes("resume"),
        yes("usage")
    ));
    if !harness["login"].is_null() {
        lines.push(tr!("  login: {}", "  connexion : {}", field(harness, "login")));
    }
    let roles: Vec<String> = harness["roles"].as_array().into_iter().flatten().map(plain).collect();
    lines.push(match roles.is_empty() {
        true => tr!("  roles: none", "  rôles : aucun"),
        false => tr!("  roles: {}", "  rôles : {}", roles.join(", ")),
    });
    if !harness["suspension"].is_null() {
        let held = &harness["suspension"];
        lines.push(tr!(
            "  held since {}: {}, next trial {}",
            "  retenu depuis {} : {}, prochain essai {}",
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
        Some(share) => tr!("{:.0}% used", "{:.0} % utilisés", share * 100.0),
        None => tr!("share not told", "part non communiquée"),
    };
    let mut line = tr!("window {name}: {used}", "fenêtre {name} : {used}");
    if !window["status"].is_null() {
        line.push_str(&format!(" · {}", field(window, "status")));
    }
    if !window["reset_at"].is_null() {
        line.push_str(&tr!(" · resets {}", " · remise à zéro {}", instant(&window["reset_at"])));
    }
    line.push_str(&tr!(" · read {}", " · lu {}", instant(&window["read_at"])));
    line
}

// ---- incidents

fn incidents_text(page: &Incidents) -> String {
    let mut lines = Vec::new();
    if page.open.is_empty() {
        lines.push(tr!("no incident", "aucun incident"));
    } else {
        lines.push(tr!("{} open", "{} en cours", page.open.len()));
        lines.extend(page.open.iter().map(incident_text));
    }
    if !page.recent.is_empty() {
        lines.push(String::new());
        lines.push(tr!("failed in the last seven days:", "échecs des sept derniers jours :"));
        for run in &page.recent {
            let cause = run.cause.map_or(String::new(), |c| format!(" · {}", why_ended(c)));
            let ended = run
                .ended_at
                .map_or(String::new(), |at| format!(" · {}", instant(&Value::from(at))));
            lines.push(tr!(
                "  run {} · card #{}{ended}{cause}",
                "  run {} · carte #{}{ended}{cause}",
                run.id,
                run.card
            ));
        }
    }
    lines.join("\n")
}

fn why_ended(cause: EndCause) -> &'static str {
    if french() { cause.french_sentence() } else { cause.sentence() }
}

/// What is wrong, since when, and what lifts it.
fn incident_text(incident: &Incident) -> String {
    let harness = incident.harness.clone().unwrap_or_default();
    let card = incident.card.map(|id| id.to_string()).unwrap_or_default();
    let resume = |harness: &str| format!("`wzdr harness resume {harness}`");
    let (what, lifts) = match incident.kind {
        IncidentKind::RunFailed => (
            incident.cause.map_or_else(
                || tr!("a run failed", "une exécution a échoué"),
                |c| why_ended(c).into(),
            ),
            tr!(
                "`wzdr card relaunch {card}`, once what went wrong is mended",
                "`wzdr card relaunch {card}`, une fois la panne réparée"
            ),
        ),
        IncidentKind::ReworkCap => (
            tr!(
                "the card was sent back as many times as it may be",
                "la carte a été renvoyée autant de fois que permis"
            ),
            format!("`wzdr card relaunch {card}`"),
        ),
        IncidentKind::ProjectNotReady => (
            incident
                .detail
                .clone()
                .unwrap_or_else(|| tr!("the repository does not open", "le dépôt ne s'ouvre pas")),
            tr!(
                "mending the repository: the cards of the project start again",
                "réparer le dépôt : les cartes du projet repartent"
            ),
        ),
        IncidentKind::HarnessUnavailable => (
            incident.detail.clone().unwrap_or_else(|| {
                tr!("the harness is not available", "le harnais n'est pas disponible")
            }),
            tr!(
                "installing and logging in the harness (`wzdr harness login {harness}`)",
                "installer et connecter le harnais (`wzdr harness login {harness}`)"
            ),
        ),
        IncidentKind::LimitReached => (
            tr!("the harness reached its usage limit", "le harnais a atteint sa limite d'usage"),
            match incident.until {
                Some(at) => {
                    let at = instant(&Value::from(at));
                    tr!("the limit resetting, expected {at}", "la remise à zéro, attendue {at}")
                }
                None => tr!(
                    "`wzdr harness resume {harness}` when the limit is over",
                    "`wzdr harness resume {harness}` quand la limite est passée"
                ),
            },
        ),
        IncidentKind::HarnessSuspended => (
            incident.cause.map_or_else(
                || tr!("the harness is held", "le harnais est retenu"),
                |c| why_ended(c).into(),
            ),
            match incident.until {
                Some(at) => {
                    let (at, resume) = (instant(&Value::from(at)), resume(&harness));
                    tr!(
                        "the next trial, {at} (or {resume})",
                        "le prochain essai, {at} (ou {resume})"
                    )
                }
                None => resume(&harness),
            },
        ),
        IncidentKind::SandboxUnavailable => (
            incident.detail.clone().unwrap_or_else(|| {
                tr!("the sandbox does not run", "le bac à sable ne fonctionne pas")
            }),
            tr!(
                "a sandbox that passes its self-test (`wzdr doctor`)",
                "un bac à sable qui passe son auto-test (`wzdr doctor`)"
            ),
        ),
    };
    let kind = serde_json::to_value(incident.kind).map(|v| plain(&v)).unwrap_or_default();
    let mut who = String::new();
    if !harness.is_empty() {
        who.push_str(&format!(" · {harness}"));
    }
    if !card.is_empty() {
        who.push_str(&tr!(" · card #{card}", " · carte #{card}"));
    }
    let since = incident
        .since
        .map_or(String::new(), |at| tr!(" · since {}", " · depuis {}", instant(&Value::from(at))));
    tr!(
        "{kind}{who}{since}\n  {}\n  lifts with: {lifts}",
        "{kind}{who}{since}\n  {}\n  levé par : {lifts}",
        one_line(&what)
    )
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- consumption

/// Tokens, and a cost that says what it does not know: « unknown », « at least ».
fn usage_text(sum: &UsageSum) -> String {
    let cost = match (sum.cost_usd, sum.runs_without_cost) {
        (None, _) => tr!("cost unknown", "coût inconnu"),
        (Some(usd), 0) => format!("${usd:.4}"),
        (Some(usd), missing) => tr!(
            "at least ${usd:.4} ({missing} runs gave none)",
            "au moins ${usd:.4} ({missing} exécutions sans coût)"
        ),
    };
    tr!(
        "{} runs · in {} · out {} · cache read {} · cache write {} · {cost}",
        "{} exécutions · entrée {} · sortie {} · cache lu {} · cache écrit {} · {cost}",
        sum.runs,
        sum.input_tokens,
        sum.output_tokens,
        sum.cache_read_tokens,
        sum.cache_write_tokens
    )
}

fn consumption_text(page: &Consumption) -> String {
    let mut lines = vec![period(page.from, page.to)];
    if page.harnesses.is_empty() {
        lines.push(tr!("no run in this period", "aucune exécution sur cette période"));
    }
    for harness in &page.harnesses {
        lines.push(format!("{}: {}", harness.harness, usage_text(&harness.total)));
        for window in &harness.windows {
            let window = serde_json::to_value(window).unwrap_or(Value::Null);
            lines.push(format!("  {}", window_line(&window)));
        }
    }
    for row in &page.rows {
        let role = row.role.as_deref().unwrap_or(pick("no role", "aucun rôle"));
        let day = instant(&Value::from(row.day));
        let day = day.split(' ').next().unwrap_or_default();
        lines.push(format!("  {day} · {} · {role}: {}", row.harness, usage_text(&row.sum)));
    }
    if page.truncated {
        lines.push(tr!(
            "the read was cut: only the newest runs are counted",
            "la lecture est coupée : seules les exécutions les plus récentes sont comptées"
        ));
    }
    lines.join("\n")
}

// ---- performance

fn span(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min {} s", secs / 60, secs % 60),
        3600..86_400 => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
        _ => tr!("{} d {} h", "{} j {} h", secs / 86_400, secs % 86_400 / 3600),
    }
}

fn stats_text(name: &str, stats: &Stats) -> String {
    match (stats.median_secs, stats.p90_secs, stats.max_secs) {
        (Some(median), Some(p90), Some(max)) => tr!(
            "{name}: {} · median {} · ninth decile {} · longest {}",
            "{name} : {} · médiane {} · neuvième décile {} · la plus longue {}",
            stats.count,
            span(median),
            span(p90),
            span(max)
        ),
        _ => tr!("{name}: none", "{name} : aucune"),
    }
}

fn performance_text(page: &Performance) -> String {
    let mut lines = vec![period(page.from, page.to)];
    for (name, stats) in [
        (
            pick("cycle (first work run to merge)", "cycle (première exécution à la fusion)"),
            &page.cycle,
        ),
        (pick("wait for a review", "attente d'une relecture"), &page.review_wait),
        (
            pick("wait for the user's validation", "attente de la validation de l'utilisateur"),
            &page.validation_wait,
        ),
        (pick("wait for the merge", "attente de la fusion"), &page.merge_wait),
        (pick("wait for an answer", "attente d'une réponse"), &page.answer_wait),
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
        lines
            .push(stats_text(&tr!("runs · {kind} · {who}", "runs · {kind} · {who}"), &group.stats));
    }
    let merged: u32 = page.merged_per_day.iter().map(|d| d.count).sum();
    let days = page.merged_per_day.len();
    lines.push(tr!(
        "cards merged: {merged} over {days} days",
        "cartes fusionnées : {merged} sur {days} jours"
    ));
    if page.truncated {
        lines.push(tr!(
            "the read was cut: only the newest are counted",
            "la lecture est coupée : seuls les plus récents sont comptés"
        ));
    }
    lines.join("\n")
}

// ---- diagnostic

fn check_text(check: &wzdr_core::ops::Check) -> String {
    let state = match check.state {
        CheckState::Ok => "ok",
        CheckState::Warning => pick("warning", "attention"),
        CheckState::Failing => pick("failing", "en échec"),
    };
    let width = if french() { 10 } else { 8 };
    let mut line = format!("{state:<width$}{:<22}{}", check.id, one_line(&check.detail));
    if let Some(fix) = &check.fix {
        line.push_str(&tr!("\n{:<width$}fix: {fix}", "\n{:<width$}à faire : {fix}", ""));
    }
    line
}

fn diagnostic(context: &Context) -> Result<(), CliError> {
    let body = context.client()?.get_raw("/api/ops/diagnostic")?;
    context.out.body(&body, &|page| typed(page, |d: &Diagnostic| each_check(d)))?;
    let page: Diagnostic = serde_json::from_str(&body).map_err(|e| {
        CliError::Usage(tr!(
            "the server's answer is not a diagnostic: {e}",
            "la réponse du serveur n'est pas un diagnostic : {e}"
        ))
    })?;
    let failing = page.checks.iter().filter(|c| c.state == CheckState::Failing).count();
    match failing {
        0 => Ok(()),
        n => Err(CliError::refused(tr!("{n} check(s) failing", "{n} vérification(s) en échec"))),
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
    let mut list: Vec<Value> = serde_json::from_str(&body).map_err(|e| {
        CliError::Usage(tr!(
            "the server's answer is not a list: {e}",
            "la réponse du serveur n'est pas une liste : {e}"
        ))
    })?;
    // Newest last, as a log reads.
    if filtered {
        list.reverse();
    }
    let text = match list.is_empty() {
        true => tr!("No event.", "Aucun événement."),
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
        line.push_str(&tr!(" · card #{}", " · carte #{}", field(event, "card_id")));
    }
    if !event["run_id"].is_null() {
        line.push_str(&tr!(" · run {}", " · run {}", field(event, "run_id")));
    }
    if !event["data"].is_null() && event["data"] != serde_json::json!({}) {
        line.push_str(&format!(" · {}", event["data"]));
    }
    line
}
