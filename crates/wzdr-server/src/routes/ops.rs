//! The operations pages and the configuration (plan I4 §8, §13.1). Each answer is computed from what
//! the store and the engine read at that moment; nothing is written (GC3, GC31).
//!
//! Every route judges the actor **first** (GC33): a token that is refused starts no probe, opens no
//! repository and reads no disk.

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::IntoParams;
use wzdr_core::dispatch;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, Timestamp};
use wzdr_core::ops::{
    self, CONSUMPTION_DAYS, Consumption, Diagnostic, INCIDENT_DAYS, Incidents, MAX_RECENT,
    MAX_USAGE_RUNS, PERF_DAYS, Performance, QuotaWindow,
};
use wzdr_core::ports::ConfigView;
use wzdr_store::Store;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiQuery, ReplyError};
use crate::state::ServerState;

const DAY_MS: i64 = 86_400_000;
/// The days of the consumption page when none is asked for.
const DEFAULT_CONSUMPTION_DAYS: u32 = 7;
/// The days of the performance page when none is asked for.
const DEFAULT_PERF_DAYS: u32 = 30;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct DaysQuery {
    /// The period, in whole days ending with the one holding now: 1, 7 or 30 for consumption; 7, 30 or 90 for performance.
    days: Option<u32>,
    /// Minutes east of UTC (e.g. 60 for Paris winter, 120 for Paris summer, -300 for New York). Defaults to 0 (UTC).
    tz_offset: Option<i32>,
}

/// Only the user and the lead read the operations: the actor is judged before anything else is asked.
fn judge(actor: &Actor) -> Result<(), ReplyError> {
    match actor {
        Actor::Human | Actor::Lead => Ok(()),
        _ => Err(Error::Forbidden("only the user or the lead may read this".into()).into()),
    }
}

/// `asked`, or `default`; a number outside `allowed` is a 400 that names the ones that pass.
fn period(asked: Option<u32>, default: u32, allowed: &[u32]) -> Result<u32, Error> {
    let days = asked.unwrap_or(default);
    if allowed.contains(&days) {
        return Ok(days);
    }
    let names: Vec<String> = allowed.iter().map(u32::to_string).collect();
    Err(Error::Invalid(format!("`days` is {days}: give one of {}", names.join(", "))))
}

/// Each harness the engine knows, what it can do, the roles that run on it, its windows.
#[utoipa::path(
    get,
    path = "/api/ops/harnesses",
    responses(
        (status = 200, description = "One sheet a harness", body = Vec<ops::HarnessSheet>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn harnesses(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<Vec<ops::HarnessSheet>>, ReplyError> {
    judge(&actor)?;
    let (status, caps) = state.engine(|e| Ok((e.status(), e.harness_caps()))).await?;
    let (roles, windows) = state.store(|s| Ok((s.roles()?, s.quota_windows()?))).await?;
    Ok(Json(ops::sheets(&status.harnesses, &caps, &roles, &windows)))
}

/// What is wrong now, and the runs that failed in the last seven days.
#[utoipa::path(
    get,
    path = "/api/ops/incidents",
    responses(
        (status = 200, description = "Open incidents and recent failures", body = Incidents),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn incidents(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<Incidents>, ReplyError> {
    judge(&actor)?;
    let snapshot = state.engine(|e| e.snapshot()).await?;
    let since = snapshot.now - INCIDENT_DAYS * DAY_MS;
    let (windows, ended, ever_ran) = state
        .store(move |s| {
            Ok((
                s.quota_windows()?,
                s.failed_runs_since(since, MAX_RECENT)?,
                s.harnesses_ever_run()?,
            ))
        })
        .await?;
    // The plan the dispatcher would make of the same picture: the page and the dispatcher agree.
    let plan = dispatch::plan(&snapshot);
    Ok(Json(ops::incidents(&snapshot, &plan, &windows, &ended, &ever_ran)))
}

/// Clamped to real-world UTC offsets (±14 h).
fn tz_offset(asked: Option<i32>) -> i32 {
    asked.unwrap_or(0).clamp(-840, 840)
}

/// The `[from, to)` window for `days` whole days ending with the one holding `at`, in `tz_offset_minutes` east of UTC.
fn day_window(at: Timestamp, days: u32, tz_offset_minutes: i32) -> (Timestamp, Timestamp) {
    let offset_ms = i64::from(tz_offset_minutes) * 60_000;
    let today = ops::day_of(at, offset_ms);
    (today - (i64::from(days) - 1) * DAY_MS, at + 1)
}

/// What the runs of the period used. The read is cut at `cap` runs, the newest kept.
fn consumption_of(
    store: &Store,
    at: Timestamp,
    days: u32,
    cap: usize,
    tz_offset_minutes: i32,
) -> Result<Consumption, Error> {
    let (from, to) = day_window(at, days, tz_offset_minutes);
    let mut runs = store.runs_started_between(from, to, cap + 1)?;
    // One more than the cap was asked for: having it is knowing that the read was cut.
    let truncated = runs.len() > cap;
    runs.truncate(cap);
    let windows: Vec<QuotaWindow> = store.quota_windows()?;
    Ok(ops::consumption_in_tz(&runs, &windows, from, to, truncated, tz_offset_minutes))
}

/// Tokens and cost by harness, role and day.
#[utoipa::path(
    get,
    path = "/api/ops/consumption",
    params(DaysQuery),
    responses(
        (status = 200, description = "Consumption of the period", body = Consumption),
        (status = 400, description = "Invalid period", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn consumption(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiQuery(query): ApiQuery<DaysQuery>,
) -> Result<Json<Consumption>, ReplyError> {
    judge(&actor)?;
    let days = period(query.days, DEFAULT_CONSUMPTION_DAYS, &CONSUMPTION_DAYS)?;
    let tz = tz_offset(query.tz_offset);
    let page = state.store(move |s| consumption_of(s, now(), days, MAX_USAGE_RUNS, tz)).await?;
    Ok(Json(page))
}

/// How long the board's steps take.
#[utoipa::path(
    get,
    path = "/api/ops/performance",
    params(DaysQuery),
    responses(
        (status = 200, description = "Performance of the period", body = Performance),
        (status = 400, description = "Invalid period", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn performance(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiQuery(query): ApiQuery<DaysQuery>,
) -> Result<Json<Performance>, ReplyError> {
    judge(&actor)?;
    let days = period(query.days, DEFAULT_PERF_DAYS, &PERF_DAYS)?;
    let tz = tz_offset(query.tz_offset);
    let at = now();
    let (from, to) = day_window(at, days, tz);
    let facts = state.store(move |s| s.performance_facts(from, to)).await?;
    Ok(Json(ops::performance_in_tz(
        &facts.cards,
        &facts.runs,
        &facts.requests,
        from,
        to,
        facts.truncated,
        tz,
    )))
}

/// The checks of the installation, each ok, a warning or failing, with what mends it.
#[utoipa::path(
    get,
    path = "/api/ops/diagnostic",
    responses(
        (status = 200, description = "The checks, in their order", body = Diagnostic),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn diagnostic(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<Diagnostic>, ReplyError> {
    judge(&actor)?;
    let (present, armed) = (state.app.watch.present(now()), state.app.watch.armed());
    let facts = state.engine(move |e| e.diag_facts(present, armed)).await?;
    Ok(Json(ops::diagnostic(&facts)))
}

/// `config.toml` as the server read it at its start.
#[utoipa::path(
    get,
    path = "/api/config",
    responses(
        (status = 200, description = "The configuration and where it is", body = ConfigView),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn config(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<ConfigView>, ReplyError> {
    judge(&actor)?;
    Ok(Json(state.engine(|e| Ok(e.config())).await?))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use wzdr_core::model::{Actor, EndCause, NewCard, NewProject, RunKind, Status, Usage};
    use wzdr_core::snapshot::Launch;
    use wzdr_store::RunEnding;

    use super::*;

    #[test]
    fn a_period_outside_the_list_names_the_ones_that_pass() {
        assert_eq!(period(None, 7, &CONSUMPTION_DAYS).unwrap(), 7);
        assert_eq!(period(Some(30), 7, &CONSUMPTION_DAYS).unwrap(), 30);
        let refused = period(Some(2), 7, &CONSUMPTION_DAYS).unwrap_err();
        assert_eq!(refused.status(), 400);
        assert!(refused.message().ends_with("1, 7, 30"), "{refused}");
    }

    #[test]
    fn day_window_starts_at_utc_midnight_and_counts_whole_days_including_today() {
        let midnight = 1_700_006_400_000_i64; // 2023-11-15T00:00:00Z
        assert_eq!(midnight.rem_euclid(DAY_MS), 0);

        for at in [midnight, midnight + 12 * 3_600_000, midnight + DAY_MS - 1] {
            assert_eq!(day_window(at, 1, 0), (midnight, at + 1));
            assert_eq!(day_window(at, 7, 0), (midnight - 6 * DAY_MS, at + 1));
            assert_eq!(day_window(at, 30, 0), (midnight - 29 * DAY_MS, at + 1));
            assert_eq!(day_window(at, 90, 0), (midnight - 89 * DAY_MS, at + 1));
        }
    }

    #[test]
    fn day_window_respects_timezone_offset() {
        let utc_midnight = 1_700_006_400_000_i64; // 2023-11-15T00:00:00Z
        // At 2023-11-14T23:30:00Z, Paris (+60 min) is already 2023-11-15T00:30:00+01:00.
        // Its day starts at 2023-11-14T23:00:00Z = utc_midnight - 1h.
        let at = utc_midnight - 30 * 60_000;
        let paris_midnight = utc_midnight - 3_600_000;
        assert_eq!(day_window(at, 1, 60), (paris_midnight, at + 1));
        // In UTC it is still 2023-11-14.
        assert_eq!(day_window(at, 1, 0), (utc_midnight - DAY_MS, at + 1));
    }

    /// The cap is a constant of `ops`, too large to reach in a test: the read takes it as an argument.
    #[test]
    fn a_read_cut_at_its_cap_says_so_and_sums_the_newest() {
        let store = Store::open_in_memory(1).unwrap();
        let project = NewProject {
            slug: "demo".into(),
            name: "Demo".into(),
            repo: "/nowhere".into(),
            main_branch: None,
            verify_cmd: None,
        };
        store.create_project(&Actor::Human, &project, 1).unwrap();
        let at = now();
        let card = NewCard {
            project: "demo".into(),
            title: "work".into(),
            description: String::new(),
            status: Some(Status::Todo),
            priority: None,
            assignee: Some("worker".into()),
            reviewer: None,
            parent_id: None,
            proposal: false,
        };
        let card = store.create_card(&Actor::Human, &card, at).unwrap();
        // Three runs, input 1, 10 and 100, the oldest first.
        for (n, input) in [(0, 1), (1, 10), (2, 100)] {
            let launch = Launch {
                card: card.id,
                kind: RunKind::Work,
                role: Some("worker".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: card.entry_seq,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            };
            let run = store.claim_run(&launch, at + n).unwrap().run.id;
            let usage = Usage { input_tokens: input, ..Usage::default() };
            let ending = RunEnding {
                cause: EndCause::Delivered,
                note: None,
                verify: None,
                reset_at: None,
                head_sha: None,
                usage,
            };
            store.end_run(run, &ending, at + n).unwrap();
        }
        let sum = |cap| {
            let page = consumption_of(&store, at + 10, 7, cap, 0).unwrap();
            (page.truncated, page.harnesses[0].total.input_tokens)
        };
        assert_eq!(sum(2), (true, 110), "the two newest");
        assert_eq!(sum(3), (false, 111), "a read that was not cut says nothing");
        assert_eq!(sum(MAX_USAGE_RUNS), (false, 111));
    }
}
