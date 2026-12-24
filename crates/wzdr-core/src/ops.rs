//! What the operations pages show (plan I4 §8): each one a pure function over what the store and the
//! engine read at that moment. Nothing here is stored, and `now` is an argument (GC2, GC31).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dispatch::suspension;
use crate::model::{
    Card, CardId, EndCause, Outcome, Request, Role, Run, RunId, RunKind, SandboxMode, Timestamp,
};
use crate::ports::{HarnessInfo, HarnessReason};
use crate::snapshot::{Plan, RunBrief, SandboxState, Snapshot, Suspension, Why};
use crate::text;

/// The move of a window's share that is worth keeping: what the harnesses resolve.
pub const QUOTA_STEP: f64 = 0.01;
/// The periods of the consumption page, in days.
pub const CONSUMPTION_DAYS: [u32; 3] = [1, 7, 30];
/// The periods of the performance page, in days.
pub const PERF_DAYS: [u32; 3] = [7, 30, 90];
/// How long a failed run stays among the past incidents.
pub const INCIDENT_DAYS: i64 = 7;
/// Past incidents listed at most.
pub const MAX_RECENT: usize = 50;
pub const MAX_PERF_CARDS: usize = 5_000;
pub const MAX_PERF_RUNS: usize = 20_000;
pub const MAX_USAGE_RUNS: usize = 50_000;
/// The age of the last backup that is said.
pub const BACKUP_STALE_SECS: i64 = 129_600;
/// A write-ahead file up to here is SQLite's own working: it folds the file into the database about
/// every four mebibytes, so a young board is all in it.
pub const WAL_QUIET_BYTES: u64 = 8 * 1024 * 1024;

const DAY_MS: i64 = 86_400_000;

/// What a harness says of one window of its quota.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct QuotaReading {
    pub name: String,
    pub label: Option<String>,
    /// The share used, 0 to 1.
    pub used: Option<f64>,
    #[schema(value_type = Option<i64>)]
    pub reset_at: Option<Timestamp>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    /// The output of a run.
    Stream,
    /// The harness's status command.
    Status,
}

/// The last reading kept of a window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct QuotaWindow {
    pub harness: String,
    pub name: String,
    pub label: Option<String>,
    pub used: Option<f64>,
    #[schema(value_type = Option<i64>)]
    pub reset_at: Option<Timestamp>,
    pub status: Option<String>,
    pub source: QuotaSource,
    #[schema(value_type = i64)]
    pub read_at: Timestamp,
}

/// Whether `reading` is kept over what is `known` of its window (§5).
pub fn quota_changed(known: Option<&QuotaWindow>, reading: &QuotaReading) -> bool {
    let Some(known) = known else { return true };
    if known.status != reading.status || known.reset_at != reading.reset_at {
        return true;
    }
    match (known.used, reading.used) {
        // The margin is for the floats: 0.15 − 0.14 falls a hair short of 0.01.
        (Some(before), Some(after)) => (after - before).abs() >= QUOTA_STEP - 1e-9,
        (before, after) => before.is_some() != after.is_some(),
    }
}

/// What an adapter declares it can do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HarnessCaps {
    pub id: String,
    pub steer: String,
    pub resume: bool,
    pub usage: bool,
    pub login: Option<String>,
}

/// One harness of the settings page (§8.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HarnessSheet {
    pub id: String,
    pub available: bool,
    pub version: Option<String>,
    pub detail: String,
    pub reason: Option<HarnessReason>,
    pub needs_network: bool,
    pub suspension: Option<Suspension>,
    pub steer: String,
    pub resume: bool,
    pub usage: bool,
    pub login: Option<String>,
    /// The active roles that run on it.
    pub roles: Vec<String>,
    pub windows: Vec<QuotaWindow>,
}

/// One sheet for each harness the engine knows, in its order.
pub fn sheets(
    harnesses: &[HarnessInfo],
    caps: &[HarnessCaps],
    roles: &[Role],
    windows: &[QuotaWindow],
) -> Vec<HarnessSheet> {
    harnesses
        .iter()
        .map(|info| {
            let can = caps.iter().find(|c| c.id == info.id);
            HarnessSheet {
                id: info.id.clone(),
                available: info.available,
                version: info.version.clone(),
                detail: info.detail.clone(),
                reason: info.reason.clone(),
                needs_network: info.needs_network,
                suspension: info.suspension.clone(),
                steer: can.map_or_else(|| "none".into(), |c| c.steer.clone()),
                resume: can.is_some_and(|c| c.resume),
                usage: can.is_some_and(|c| c.usage),
                login: can.and_then(|c| c.login.clone()),
                roles: roles
                    .iter()
                    .filter(|r| r.active && r.harness == info.id)
                    .map(|r| r.name.clone())
                    .collect(),
                windows: windows.iter().filter(|w| w.harness == info.id).cloned().collect(),
            }
        })
        .collect()
}

/// The kinds of the table of §8.2, in its order: the order of [`Incidents::open`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IncidentKind {
    RunFailed,
    ReworkCap,
    ProjectNotReady,
    HarnessUnavailable,
    LimitReached,
    HarnessSuspended,
    SandboxUnavailable,
}

/// Something that is wrong now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Incident {
    pub kind: IncidentKind,
    #[schema(value_type = Option<i64>)]
    pub since: Option<Timestamp>,
    pub harness: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub card: Option<CardId>,
    #[schema(value_type = Option<i64>)]
    pub run: Option<RunId>,
    pub cause: Option<EndCause>,
    pub why: Option<Why>,
    /// The instant it is expected to lift by itself.
    #[schema(value_type = Option<i64>)]
    pub until: Option<Timestamp>,
    /// The words of the harness, the probe or the self-test, as they came.
    pub detail: Option<String>,
    /// The code of an unavailable harness's cause.
    pub reason: Option<HarnessReason>,
}

impl Incident {
    fn of(kind: IncidentKind) -> Incident {
        Incident {
            kind,
            since: None,
            harness: None,
            card: None,
            run: None,
            cause: None,
            why: None,
            until: None,
            detail: None,
            reason: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Incidents {
    pub open: Vec<Incident>,
    /// The runs that failed and were counted in the last [`INCIDENT_DAYS`], newest first.
    pub recent: Vec<RunBrief>,
}

/// Open while its cause holds, read from the picture the dispatcher decides on and the plan it gives.
/// `ended` may hold any run: the past ones are picked here.
pub fn incidents(
    snapshot: &Snapshot,
    plan: &Plan,
    windows: &[QuotaWindow],
    ended: &[RunBrief],
    ever_ran: &BTreeSet<String>,
) -> Incidents {
    let mut open = card_incidents(snapshot, plan);
    open.extend(harness_incidents(snapshot, windows, ever_ran));
    let sandboxed = snapshot.roles.iter().any(|r| r.active && r.sandbox == SandboxMode::Enforced);
    if !snapshot.sandbox.ok && sandboxed {
        open.push(Incident {
            detail: Some(snapshot.sandbox.detail.clone()),
            ..Incident::of(IncidentKind::SandboxUnavailable)
        });
    }
    // Stable: within a kind, cards stay by id and harnesses by name.
    open.sort_by_key(|i| i.kind as u8);

    let since = snapshot.now - INCIDENT_DAYS * DAY_MS;
    let mut recent: Vec<RunBrief> = ended
        .iter()
        .filter(|r| {
            r.cause.is_some_and(|c| c.outcome() == Outcome::Failed && c.counted())
                && r.ended_at.is_some_and(|at| at >= since)
        })
        .cloned()
        .collect();
    recent.sort_by_key(|r| std::cmp::Reverse((r.ended_at, r.id)));
    recent.truncate(MAX_RECENT);
    Incidents { open, recent }
}

fn card_incidents(snapshot: &Snapshot, plan: &Plan) -> Vec<Incident> {
    let mut found = Vec::new();
    let mut projects = BTreeSet::new();
    for facts in &snapshot.cards {
        let card = &facts.card;
        let Some(why) = plan.why.get(&card.id) else { continue };
        let incident = match why {
            Why::AlreadyRan { run, cause } if cause.outcome() == Outcome::Failed => Incident {
                since: facts.runs.iter().find(|r| r.id == *run).and_then(|r| r.ended_at),
                card: Some(card.id),
                run: Some(*run),
                cause: Some(*cause),
                ..Incident::of(IncidentKind::RunFailed)
            },
            Why::ReworkCapReached { .. } => Incident {
                since: Some(card.entered_at),
                card: Some(card.id),
                ..Incident::of(IncidentKind::ReworkCap)
            },
            Why::ProjectNotReady { detail } if projects.insert(card.project_id) => Incident {
                detail: Some(detail.clone()),
                ..Incident::of(IncidentKind::ProjectNotReady)
            },
            _ => continue,
        };
        found.push(Incident { why: Some(why.clone()), ..incident });
    }
    found
}

/// A window that refuses, until its reset. One that names no reset is believed until another reading.
fn refuses(window: &QuotaWindow, now: Timestamp) -> bool {
    window.status.as_deref().is_some_and(|s| !s.starts_with("allowed"))
        && window.reset_at.is_none_or(|reset| reset > now)
}

fn harness_incidents(
    snapshot: &Snapshot,
    windows: &[QuotaWindow],
    ever_ran: &BTreeSet<String>,
) -> Vec<Incident> {
    let used: BTreeSet<&str> =
        snapshot.roles.iter().filter(|r| r.active).map(|r| r.harness.as_str()).collect();
    let mut found = Vec::new();
    for id in &used {
        // A harness no run was ever started on is a step of the installation, not an incident.
        let (reason, detail) = match snapshot.harnesses.iter().find(|h| h.id == *id) {
            Some(h) if h.available => continue,
            Some(_) if !ever_ran.contains(*id) => continue,
            Some(h) => (h.reason.clone(), h.detail.clone()),
            None => (None, text::no_adapter()),
        };
        found.push(Incident {
            harness: Some((*id).to_owned()),
            detail: Some(detail),
            reason,
            ..Incident::of(IncidentKind::HarnessUnavailable)
        });
    }
    let ids: BTreeSet<&str> = snapshot
        .harnesses
        .iter()
        .map(|h| h.id.as_str())
        .chain(windows.iter().map(|w| w.harness.as_str()))
        .collect();
    for id in ids {
        let held = snapshot
            .harnesses
            .iter()
            .find(|h| h.id == id)
            .and_then(|h| suspension(h, snapshot.now));
        let limit = held.as_ref().filter(|s| s.cause == EndCause::HarnessLimit);
        let refusing: Vec<&QuotaWindow> =
            windows.iter().filter(|w| w.harness == id && refuses(w, snapshot.now)).collect();
        // The limit is one incident, whether the runs, the windows or both say it.
        if limit.is_some() || !refusing.is_empty() {
            found.push(Incident {
                since: limit.map(|s| s.since).or(refusing.iter().map(|w| w.read_at).min()),
                harness: Some(id.to_owned()),
                cause: limit.map(|s| s.cause),
                until: refusing
                    .iter()
                    .filter_map(|w| w.reset_at)
                    .chain(limit.map(|s| s.next_trial_at))
                    .max(),
                detail: refusing.first().and_then(|w| w.status.clone()),
                ..Incident::of(IncidentKind::LimitReached)
            });
        }
        if let Some(s) = held.filter(|s| s.cause != EndCause::HarnessLimit) {
            found.push(Incident {
                since: Some(s.since),
                harness: Some(id.to_owned()),
                cause: Some(s.cause),
                until: Some(s.next_trial_at),
                ..Incident::of(IncidentKind::HarnessSuspended)
            });
        }
    }
    found
}

/// Tokens and cost of a set of runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct UsageSum {
    pub runs: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// The sum of the costs that were given; none when none was.
    pub cost_usd: Option<f64>,
    pub runs_without_cost: u32,
}

impl UsageSum {
    fn add(&mut self, run: &Run) {
        let usage = &run.usage;
        self.runs += 1;
        self.input_tokens = self.input_tokens.saturating_add(usage.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(usage.output_tokens);
        self.cache_read_tokens = self.cache_read_tokens.saturating_add(usage.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.saturating_add(usage.cache_write_tokens);
        match usage.cost_usd {
            Some(cost) => self.cost_usd = Some(self.cost_usd.unwrap_or(0.0) + cost),
            None => self.runs_without_cost += 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct UsageRow {
    pub harness: String,
    pub role: Option<String>,
    /// Midnight of the day in the requested timezone offset (UTC when none is given).
    #[schema(value_type = i64)]
    pub day: Timestamp,
    pub sum: UsageSum,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HarnessUsage {
    pub harness: String,
    pub total: UsageSum,
    pub windows: Vec<QuotaWindow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Consumption {
    #[schema(value_type = i64)]
    pub from: Timestamp,
    #[schema(value_type = i64)]
    pub to: Timestamp,
    pub harnesses: Vec<HarnessUsage>,
    pub rows: Vec<UsageRow>,
    /// The read was cut at [`MAX_USAGE_RUNS`].
    pub truncated: bool,
}

/// Midnight of the day holding `at` in the timezone offset `offset_ms` east of UTC.
pub fn day_of(at: Timestamp, offset_ms: i64) -> Timestamp {
    ((at + offset_ms).div_euclid(DAY_MS) * DAY_MS) - offset_ms
}

/// Every run with a harness that started in `[from, to)`, ended or not, grouped by UTC day.
pub fn consumption(
    runs: &[Run],
    windows: &[QuotaWindow],
    from: Timestamp,
    to: Timestamp,
    truncated: bool,
) -> Consumption {
    consumption_in_tz(runs, windows, from, to, truncated, 0)
}

/// Every run with a harness that started in `[from, to)`, ended or not, grouped by local day
/// using `tz_offset_minutes` east of UTC.
pub fn consumption_in_tz(
    runs: &[Run],
    windows: &[QuotaWindow],
    from: Timestamp,
    to: Timestamp,
    truncated: bool,
    tz_offset_minutes: i32,
) -> Consumption {
    let offset_ms = i64::from(tz_offset_minutes) * 60_000;
    let mut totals: BTreeMap<&str, UsageSum> = BTreeMap::new();
    let mut rows: BTreeMap<(&str, Option<&str>, Timestamp), UsageSum> = BTreeMap::new();
    for run in runs {
        if run.kind == RunKind::Merge || run.started_at < from || run.started_at >= to {
            continue;
        }
        let Some(harness) = run.harness.as_deref() else { continue };
        totals.entry(harness).or_default().add(run);
        rows.entry((harness, run.role.as_deref(), day_of(run.started_at, offset_ms)))
            .or_default()
            .add(run);
    }
    // A harness that tells a window is shown, though no run of the period was its own.
    for window in windows {
        totals.entry(&window.harness).or_default();
    }
    Consumption {
        from,
        to,
        harnesses: totals
            .into_iter()
            .map(|(harness, total)| HarnessUsage {
                harness: harness.to_owned(),
                total,
                windows: windows.iter().filter(|w| w.harness == harness).cloned().collect(),
            })
            .collect(),
        rows: rows
            .into_iter()
            .map(|((harness, role, day), sum)| UsageRow {
                harness: harness.to_owned(),
                role: role.map(str::to_owned),
                day,
                sum,
            })
            .collect(),
        truncated,
    }
}

/// Durations in seconds; all none when the count is 0.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Stats {
    pub count: u32,
    pub median_secs: Option<u64>,
    pub p90_secs: Option<u64>,
    pub max_secs: Option<u64>,
}

impl Stats {
    /// Nearest rank: each figure is a duration that happened.
    fn of(mut secs: Vec<u64>) -> Stats {
        secs.sort_unstable();
        let rank = |tenths: usize| {
            let rank = (secs.len() * tenths).div_ceil(10);
            rank.checked_sub(1).and_then(|i| secs.get(i).copied())
        };
        Stats {
            count: u32::try_from(secs.len()).unwrap_or(u32::MAX),
            median_secs: rank(5),
            p90_secs: rank(9),
            max_secs: secs.last().copied(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RunStats {
    pub kind: RunKind,
    pub harness: Option<String>,
    pub role: Option<String>,
    pub stats: Stats,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DayCount {
    #[schema(value_type = i64)]
    pub day: Timestamp,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Performance {
    #[schema(value_type = i64)]
    pub from: Timestamp,
    #[schema(value_type = i64)]
    pub to: Timestamp,
    pub cycle: Stats,
    pub review_wait: Stats,
    pub validation_wait: Stats,
    pub merge_wait: Stats,
    pub answer_wait: Stats,
    pub runs: Vec<RunStats>,
    /// The days that merged something, oldest first.
    pub merged_per_day: Vec<DayCount>,
    pub truncated: bool,
}

/// Whole seconds; a clock that stepped back gives 0.
fn secs(from: Timestamp, to: Timestamp) -> u64 {
    u64::try_from(to.saturating_sub(from) / 1000).unwrap_or(0)
}

/// A run's kind (as its rank), harness and role.
type RunGroup<'a> = (u8, Option<&'a str>, Option<&'a str>);

/// The figures of §8.4 for `[from, to)`, from rows the board keeps: no event is read.
pub fn performance(
    cards: &[Card],
    runs: &[Run],
    requests: &[Request],
    from: Timestamp,
    to: Timestamp,
    truncated: bool,
) -> Performance {
    performance_in_tz(cards, runs, requests, from, to, truncated, 0)
}

/// The figures of §8.4 for `[from, to)`, grouped by local day using `tz_offset_minutes` east of UTC.
pub fn performance_in_tz(
    cards: &[Card],
    runs: &[Run],
    requests: &[Request],
    from: Timestamp,
    to: Timestamp,
    truncated: bool,
    tz_offset_minutes: i32,
) -> Performance {
    let offset_ms = i64::from(tz_offset_minutes) * 60_000;
    let within = |at: &Timestamp| *at >= from && *at < to;
    let mut of_card: BTreeMap<CardId, Vec<&Run>> = BTreeMap::new();
    for run in runs {
        of_card.entry(run.card_id).or_default().push(run);
    }
    let runs_of = |card: CardId| of_card.get(&card).into_iter().flatten().copied();

    let (mut cycle, mut validation_wait, mut merge_wait) = (Vec::new(), Vec::new(), Vec::new());
    let mut merged: BTreeMap<Timestamp, u32> = BTreeMap::new();
    for card in cards {
        if let Some(merged_at) = card.merged_at.filter(within) {
            *merged.entry(day_of(merged_at, offset_ms)).or_default() += 1;
            let first_work =
                runs_of(card.id).filter(|r| r.kind == RunKind::Work).map(|r| r.started_at).min();
            cycle.extend(first_work.map(|at| secs(at, merged_at)));
            merge_wait.extend(card.validated_at.map(|at| secs(at, merged_at)));
        }
        if let Some(validated_at) = card.validated_at.filter(within) {
            // A review is a run that gave its verdict.
            let reviewed = runs_of(card.id)
                .filter(|r| r.kind == RunKind::Review && r.cause == Some(EndCause::Delivered))
                .filter_map(|r| r.ended_at)
                .filter(|at| *at <= validated_at)
                .max();
            validation_wait.extend(reviewed.map(|at| secs(at, validated_at)));
        }
    }

    let review_wait = runs
        .iter()
        .filter(|r| r.kind == RunKind::Review && within(&r.started_at))
        .filter_map(|review| {
            runs_of(review.card_id)
                .filter(|r| r.kind == RunKind::Work && r.cause == Some(EndCause::Delivered))
                .filter_map(|r| r.ended_at)
                .filter(|at| *at <= review.started_at)
                .max()
                .map(|at| secs(at, review.started_at))
        })
        .collect();

    let answer_wait = requests
        .iter()
        .filter_map(|r| Some((r.asked_at, r.answered_at.filter(within)?)))
        .map(|(asked, answered)| secs(asked, answered))
        .collect();

    // By kind (work, review, merge), then harness and role.
    let mut lasted: BTreeMap<RunGroup, (RunKind, Vec<u64>)> = BTreeMap::new();
    for run in runs {
        let Some(ended_at) = run.ended_at.filter(within) else { continue };
        lasted
            .entry((run.kind as u8, run.harness.as_deref(), run.role.as_deref()))
            .or_insert_with(|| (run.kind, Vec::new()))
            .1
            .push(secs(run.started_at, ended_at));
    }

    Performance {
        from,
        to,
        cycle: Stats::of(cycle),
        review_wait: Stats::of(review_wait),
        validation_wait: Stats::of(validation_wait),
        merge_wait: Stats::of(merge_wait),
        answer_wait: Stats::of(answer_wait),
        runs: lasted
            .into_iter()
            .map(|((_, harness, role), (kind, secs))| RunStats {
                kind,
                harness: harness.map(str::to_owned),
                role: role.map(str::to_owned),
                stats: Stats::of(secs),
            })
            .collect(),
        merged_per_day: merged.into_iter().map(|(day, count)| DayCount { day, count }).collect(),
        truncated,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckState {
    Ok,
    Warning,
    Failing,
}

/// One line of the diagnostic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Check {
    pub id: String,
    pub state: CheckState,
    pub detail: String,
    /// The detail as data, for a page that speaks another language; none when the detail is a value
    /// or the machine's own words. A page that knows no note shows `detail`.
    pub note: Option<CheckNote>,
    /// The command that mends it.
    pub fix: Option<String>,
}

/// The detail of a check as data, for a page that puts it in its own language; the prose stays in
/// [`Check::detail`], said by the CLI and by a page that has no words for the note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum CheckNote {
    Server {
        version: String,
        schema: u32,
        running_secs: u64,
    },
    Database {
        db_bytes: u64,
        wal_bytes: u64,
    },
    /// The age of the last backup in hours; none when there is no backup.
    Backup {
        hours: Option<u64>,
    },
    NoTick {
        secs: u64,
    },
    DispatcherPaused,
    DispatcherRunning,
    /// Git answers nothing.
    GitSilent,
    Skills {
        installed: u32,
        /// The skills to look at, by name.
        look_at: Vec<String>,
    },
    Lead {
        present: bool,
        watching: bool,
    },
    /// The sandbox's own message, the machine's words: the page wraps it as the setup page does.
    SandboxFailure,
    /// A harness the probe names a reason for: the page says the reason as the incidents page does,
    /// and the probe's own words stay the detail.
    Harness {
        reason: HarnessReason,
    },
}

/// A repository of a project, as the engine opened it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RepoFact {
    pub project: String,
    /// None: the project's own.
    pub name: Option<String>,
    pub path: String,
    /// Git's sentence when it does not open or lacks its main branch.
    pub problem: Option<String>,
}

/// An installed skill, as `wzdr skills` sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SkillFact {
    pub name: String,
    pub edited: bool,
    /// A newer text waits beside it.
    pub newer: bool,
    pub oversize: bool,
}

/// What the engine looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DiagFacts {
    #[schema(value_type = i64)]
    pub now: Timestamp,
    pub version: String,
    pub schema: u32,
    #[schema(value_type = i64)]
    pub started_at: Timestamp,
    pub db_bytes: u64,
    pub wal_bytes: u64,
    #[schema(value_type = Option<i64>)]
    pub first_event_at: Option<Timestamp>,
    #[schema(value_type = Option<i64>)]
    pub last_backup_at: Option<Timestamp>,
    pub paused: bool,
    #[schema(value_type = Option<i64>)]
    pub last_tick_at: Option<Timestamp>,
    pub tick_ms: u64,
    pub sandbox_backend: String,
    pub sandbox: SandboxState,
    pub git: Option<String>,
    pub repos: Vec<RepoFact>,
    pub harnesses: Vec<HarnessInfo>,
    pub roles: Vec<Role>,
    pub skills: Vec<SkillFact>,
    pub lead_present: bool,
    pub lead_armed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Diagnostic {
    pub checks: Vec<Check>,
}

fn check(id: impl Into<String>, state: CheckState, detail: impl Into<String>) -> Check {
    Check { id: id.into(), state, detail: detail.into(), note: None, fix: None }
}

/// A check whose detail is a fixed sentence of the server: the sentence stays, and its data goes
/// beside it, for a page that speaks another language.
fn noted(
    id: impl Into<String>,
    state: CheckState,
    detail: impl Into<String>,
    note: CheckNote,
) -> Check {
    Check { id: id.into(), state, detail: detail.into(), note: Some(note), fix: None }
}

fn mended_by(check: Check, fix: &str) -> Check {
    Check { fix: Some(fix.into()), ..check }
}

/// The checks of §8.5, in the order of its table.
pub fn diagnostic(facts: &DiagFacts) -> Diagnostic {
    let running = secs(facts.started_at, facts.now);
    let server = CheckNote::Server {
        version: facts.version.clone(),
        schema: facts.schema,
        running_secs: running,
    };
    let mut checks = vec![
        noted(
            "server",
            CheckState::Ok,
            format!(
                "version {}, schema {}, running for {} s",
                facts.version, facts.schema, running
            ),
            server,
        ),
        database(facts),
        backup(facts),
        dispatcher(facts),
        match facts.sandbox.ok {
            true => check("sandbox", CheckState::Ok, &facts.sandbox_backend),
            false => noted(
                "sandbox",
                CheckState::Failing,
                &facts.sandbox.detail,
                CheckNote::SandboxFailure,
            ),
        },
        match &facts.git {
            Some(version) => check("git", CheckState::Ok, version),
            None => noted(
                "git",
                CheckState::Failing,
                "`git --version` answers nothing",
                CheckNote::GitSilent,
            ),
        },
    ];
    checks.extend(facts.repos.iter().map(|repo| {
        let id = match &repo.name {
            Some(name) => format!("repo:{}/{name}", repo.project),
            None => format!("repo:{}", repo.project),
        };
        match &repo.problem {
            Some(problem) => check(id, CheckState::Failing, problem),
            None => check(id, CheckState::Ok, &repo.path),
        }
    }));
    checks.extend(facts.harnesses.iter().map(|harness| {
        let used = facts.roles.iter().any(|r| r.active && r.harness == harness.id);
        let state = match (harness.available, used) {
            (true, _) => CheckState::Ok,
            (false, true) => CheckState::Failing,
            (false, false) => CheckState::Warning,
        };
        Check {
            id: format!("harness:{}", harness.id),
            state,
            detail: harness.detail.clone(),
            note: harness.reason.clone().map(|reason| CheckNote::Harness { reason }),
            fix: None,
        }
    }));
    checks.push(skills(&facts.skills));
    checks.push(match facts.lead_present {
        false => noted(
            "lead",
            CheckState::Warning,
            "no session of the lead is present",
            CheckNote::Lead { present: false, watching: facts.lead_armed },
        ),
        true if !facts.lead_armed => noted(
            "lead",
            CheckState::Warning,
            "the lead's session is not watching",
            CheckNote::Lead { present: true, watching: false },
        ),
        true => noted(
            "lead",
            CheckState::Ok,
            "the lead's session is watching",
            CheckNote::Lead { present: true, watching: true },
        ),
    });
    Diagnostic { checks }
}

fn database(facts: &DiagFacts) -> Check {
    let state = match facts.wal_bytes > facts.db_bytes.max(WAL_QUIET_BYTES) {
        true => CheckState::Warning,
        false => CheckState::Ok,
    };
    let detail =
        format!("{} bytes, and {} bytes in the write-ahead file", facts.db_bytes, facts.wal_bytes);
    let note = CheckNote::Database { db_bytes: facts.db_bytes, wal_bytes: facts.wal_bytes };
    noted("database", state, detail, note)
}

fn backup(facts: &DiagFacts) -> Check {
    let older = |at: Timestamp, limit_ms: i64| facts.now.saturating_sub(at) > limit_ms;
    let hours = facts.last_backup_at.map(|at| secs(at, facts.now) / 3600);
    let detail = match hours {
        Some(hours) => format!("the last backup is {hours} h old"),
        None => "there is no backup".into(),
    };
    let note = CheckNote::Backup { hours };
    let stale = facts.last_backup_at.is_none_or(|at| older(at, BACKUP_STALE_SECS * 1000));
    // A board younger than a day has not had its daily copy yet.
    if stale && facts.first_event_at.is_some_and(|at| older(at, DAY_MS)) {
        mended_by(noted("backup", CheckState::Warning, detail, note), "wzdr backup")
    } else {
        noted("backup", CheckState::Ok, detail, note)
    }
}

fn dispatcher(facts: &DiagFacts) -> Check {
    // A server that has not ticked yet is counted from its start.
    let last = facts.last_tick_at.unwrap_or(facts.started_at);
    let silent = u64::try_from(facts.now.saturating_sub(last)).unwrap_or(0);
    if silent > facts.tick_ms.saturating_mul(2) {
        let secs = silent / 1000;
        noted(
            "dispatcher",
            CheckState::Failing,
            format!("no tick for {secs} s"),
            CheckNote::NoTick { secs },
        )
    } else if facts.paused {
        let paused = noted(
            "dispatcher",
            CheckState::Warning,
            "the dispatcher is paused",
            CheckNote::DispatcherPaused,
        );
        mended_by(paused, "wzdr setting set dispatcher.paused off")
    } else {
        noted(
            "dispatcher",
            CheckState::Ok,
            "the dispatcher is running",
            CheckNote::DispatcherRunning,
        )
    }
}

fn skills(skills: &[SkillFact]) -> Check {
    let found: Vec<&str> = skills
        .iter()
        .filter(|s| (s.edited && s.newer) || s.oversize)
        .map(|s| s.name.as_str())
        .collect();
    let installed = u32::try_from(skills.len()).unwrap_or(u32::MAX);
    let note = CheckNote::Skills {
        installed,
        look_at: found.iter().map(|name| (*name).to_owned()).collect(),
    };
    if found.is_empty() {
        return noted("skills", CheckState::Ok, format!("{} skills installed", skills.len()), note);
    }
    let detail = format!("to look at: {}", found.join(", "));
    mended_by(noted("skills", CheckState::Warning, detail, note), "wzdr skills")
}
