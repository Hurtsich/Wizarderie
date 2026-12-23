//! Whether each card starts, and why not (plan §8). Pure: the one place where « does this card
//! start » is decided, so that the dispatcher and its explanation cannot disagree.

use std::cmp::{Ordering, Reverse};
use std::collections::BTreeMap;

use crate::model::{
    Card, CardId, CauseClass, CrossHarness, Duty, EndCause, Network, Outcome, Priority, Proposal,
    ReviewState, Role, RunKind, SandboxMode, Status, Timestamp,
};
use crate::rules::{MAX_REWORK, independent, lead_may_validate};
use crate::snapshot::{CardFacts, HarnessState, Launch, Plan, RunBrief, Snapshot, Suspension, Why};
use crate::text;

/// Launches of a card again after a failure of the machine, in one entry.
pub const MACHINE_RETRIES: u32 = 1;
pub const RETRY_DELAY_MS: i64 = 30_000;
/// `harness_error` ends in a row that suspend a harness.
pub const ERRORS_TO_SUSPEND: usize = 3;
pub const TRIAL_FIRST_MS: i64 = 600_000;
pub const TRIAL_MAX_MS: i64 = 3_600_000;
/// Waited after the instant the provider gave for its reset.
pub const TRIAL_MARGIN_MS: i64 = 60_000;

/// A card that asks for a run: what is left to decide is whether a gate holds it.
struct Candidate<'a> {
    facts: &'a CardFacts,
    kind: RunKind,
    /// `None` for a merge.
    role: Option<&'a Role>,
    /// The run whose session the new one resumes.
    resumed: Option<&'a RunBrief>,
    /// The entry already has a run of this kind.
    retry: bool,
}

impl Candidate<'_> {
    fn card(&self) -> &Card {
        &self.facts.card
    }

    /// Merge, review, a work run that resumes or retries, a new work run.
    fn rank(&self) -> u8 {
        match self.kind {
            RunKind::Merge => 0,
            RunKind::Review => 1,
            RunKind::Work if self.resumed.is_some() || self.retry => 2,
            RunKind::Work => 3,
        }
    }

    fn order(&self, other: &Self) -> Ordering {
        let key = |c: &Self| (c.rank(), Reverse::<Priority>(c.card().priority));
        key(self)
            .cmp(&key(other))
            .then_with(|| self.card().position.total_cmp(&other.card().position))
            .then_with(|| self.card().id.cmp(&other.card().id))
    }
}

/// The slots taken: by the active runs, then by the launches of the plan being made.
#[derive(Default)]
struct Slots {
    /// Role and instance.
    instances: Vec<(String, u32)>,
    /// The cards that hold a slot of the board.
    board: Vec<CardId>,
    /// Project and card of each merge.
    merges: Vec<(i64, CardId)>,
}

impl Slots {
    fn of(s: &Snapshot) -> Slots {
        let mut slots = Slots::default();
        for run in &s.active {
            if run.kind == RunKind::Merge {
                if let Some(f) = s.cards.iter().find(|f| f.card.id == run.card) {
                    slots.merges.push((f.card.project_id, run.card));
                }
            } else {
                slots.board.push(run.card);
            }
            if let (Some(role), Some(instance)) = (&run.role, run.instance) {
                slots.instances.push((role.clone(), instance));
            }
        }
        slots
    }

    fn running(&self, role: &str) -> usize {
        self.instances.iter().filter(|(name, _)| name == role).count()
    }

    fn free_instance(&self, role: &str) -> u32 {
        (1..).find(|n| !self.instances.iter().any(|(name, i)| name == role && i == n)).unwrap_or(1)
    }
}

/// Every card of the snapshot gets one reason; `launches` is in the order to claim them.
pub fn plan(s: &Snapshot) -> Plan {
    let mut why = BTreeMap::new();
    let mut candidates = Vec::new();
    for facts in &s.cards {
        match wish(s, facts) {
            Ok(candidate) => candidates.push(candidate),
            Err(reason) => {
                why.insert(facts.card.id, reason);
            }
        }
    }
    candidates.sort_by(|a, b| a.order(b));

    let mut slots = Slots::of(s);
    let suspensions: BTreeMap<&str, Suspension> =
        s.harnesses.iter().filter_map(|h| Some((h.id.as_str(), suspension(h, s.now)?))).collect();
    let trials = choose_trials(s, &slots, &candidates, &suspensions);

    let mut launches = Vec::new();
    for c in &candidates {
        let id = c.card().id;
        if let Some(reason) = gate(s, &slots, c, &suspensions, &trials) {
            why.insert(id, reason);
            continue;
        }
        let role = c.role.map(|r| r.name.clone());
        let harness = c.role.map(|r| r.harness.clone());
        let instance = role.as_deref().map(|r| slots.free_instance(r));
        let trial = harness.as_deref().is_some_and(|h| suspensions.contains_key(h));
        match (&role, instance) {
            (Some(role), Some(instance)) => {
                slots.instances.push((role.clone(), instance));
                slots.board.push(id);
            }
            _ => slots.merges.push((c.card().project_id, id)),
        }
        why.insert(id, Why::WillLaunch { kind: c.kind, role: role.clone(), instance });
        launches.push(Launch {
            card: id,
            kind: c.kind,
            role,
            instance,
            harness,
            entry_seq: c.card().entry_seq,
            resumed_from: c.resumed.map(|r| r.id),
            session: c.resumed.and_then(|r| r.session.clone()),
            sandboxed: c.role.is_none_or(|r| r.sandbox == SandboxMode::Enforced),
            trial,
        });
    }
    Plan { launches, why }
}

/// What the card asks for by its column and its entry, or why it asks for nothing (§8.2, §8.3).
fn wish<'a>(s: &'a Snapshot, facts: &'a CardFacts) -> Result<Candidate<'a>, Why> {
    let card = &facts.card;
    if let Some(run) = s.active.iter().find(|r| r.card == card.id) {
        let who = match (&run.role, run.instance) {
            (Some(role), Some(instance)) => format!("{role}-{instance}"),
            _ => "system".into(),
        };
        return Err(Why::Running { run: run.id, kind: run.kind, who, since: run.started_at });
    }
    // The snapshot holds no archived card; one that slipped in asks for nothing.
    if card.archived_at.is_some() {
        return Err(Why::Backlog);
    }
    if card.status == Status::Done
        && let Some(sha) = &card.merged_sha
    {
        return Err(match sha.as_str() {
            "" => Why::NothingToMerge,
            _ => Why::Merged { sha: sha.clone() },
        });
    }
    if let Some(freeze) = &card.frozen {
        return Err(Why::Frozen {
            by: freeze.by.clone(),
            reason: freeze.reason.clone(),
            until_cards: freeze.until_cards.clone(),
            until_request: freeze.until_request,
        });
    }
    let (kind, role) = match card.status {
        Status::Backlog => {
            return Err(match card.proposal {
                Some(Proposal::Open) => Why::Proposal,
                _ => Why::Backlog,
            });
        }
        Status::Todo | Status::InProgress => {
            let role = assignee(s, card)?;
            if card.rework_rounds > MAX_REWORK {
                return Err(Why::ReworkCapReached { rounds: card.rework_rounds });
            }
            (RunKind::Work, Some(role))
        }
        Status::Review => {
            if card.review_state == Some(ReviewState::Approved) {
                return Err(Why::AwaitingValidation {
                    approved_by: card.reviewed_by.clone().unwrap_or_default(),
                    delegation: lead_may_validate(
                        card,
                        facts.author_harness.as_deref(),
                        &s.settings,
                    )
                    .is_ok(),
                });
            }
            (RunKind::Review, Some(reviewer(s, facts)?))
        }
        // Nothing ahead included: only a merge run records that there was nothing to merge, which is
        // what thaws the cards waiting for this one and removes its worktree.
        Status::Done => match &card.pull_request {
            // The merge run is over: the forge has the card, and the queue is free behind it.
            Some(url) => {
                return Err(Why::AwaitingPullRequest {
                    url: url.clone(),
                    detail: facts.pull_request_detail.clone(),
                    reason: facts.pull_request_reason.clone(),
                });
            }
            None => (RunKind::Merge, None),
        },
    };
    let retry = entry_allows(s.now, facts, kind)?;
    let resumed = role.and_then(|role| {
        facts.runs.iter().find(|r| {
            r.kind == kind
                && r.role.as_deref() == Some(&role.name)
                && r.harness.as_deref() == Some(&role.harness)
                && r.ended_at.is_some()
                && r.session.is_some()
        })
    });
    Ok(Candidate { facts, kind, role, resumed, retry })
}

fn assignee<'a>(s: &'a Snapshot, card: &Card) -> Result<&'a Role, Why> {
    let name = card.assignee.as_deref().unwrap_or_default();
    match name {
        "" => Err(Why::NoAssignee),
        "user" | "lead" => Err(Why::AssigneeActs { who: name.into() }),
        _ => holder(s, name, Duty::Work),
    }
}

/// The role `name`, active and of this duty. A role of the other duty is none of this one's.
fn holder<'a>(s: &'a Snapshot, name: &str, duty: Duty) -> Result<&'a Role, Why> {
    match s.roles.iter().find(|r| r.name == name) {
        Some(role) if role.duty != duty => Err(Why::RoleUnknown { role: name.into() }),
        Some(role) if !role.active => Err(Why::RoleInactive { role: name.into() }),
        Some(role) => Ok(role),
        None => Err(Why::RoleUnknown { role: name.into() }),
    }
}

fn reviewer<'a>(s: &'a Snapshot, facts: &CardFacts) -> Result<&'a Role, Why> {
    let author = facts.author_harness.as_deref();
    let rule = s.settings.cross_harness;
    match facts.card.reviewer.as_deref().unwrap_or_default() {
        "" => {
            let available = |id: &str| s.harnesses.iter().any(|h| h.id == id && h.available);
            let name = pick_reviewer(&s.roles, author, rule, &available)?;
            holder(s, &name, Duty::Review)
        }
        who @ ("user" | "lead") => Err(Why::ReviewerActs { who: who.into() }),
        name => {
            let role = holder(s, name, Duty::Review)?;
            // Its verdict would be refused: the run is not worth starting.
            if !independent(Some(&role.harness), author, rule) {
                return Err(Why::NoIndependentReviewer {
                    author_harness: author.unwrap_or_default().into(),
                });
            }
            Ok(role)
        }
    }
}

/// The table of §8.3 on the runs of this kind in the current entry. `Ok(true)` is a retry.
fn entry_allows(now: Timestamp, facts: &CardFacts, kind: RunKind) -> Result<bool, Why> {
    let entry = || {
        facts
            .runs
            .iter()
            .filter(|r| r.kind == kind && r.entry_seq == facts.card.entry_seq)
            .filter_map(|r| Some((r, r.cause?, r.ended_at?)))
    };
    let Some((last, cause, ended_at)) = entry().next() else {
        return Ok(false);
    };
    let spent = Why::AlreadyRan { run: last.id, cause };
    match cause.class() {
        CauseClass::Ok => Err(match facts.open_request {
            Some(request) if cause == EndCause::Asked => Why::AwaitingAnswer { request },
            _ => spent,
        }),
        // A stop of the server is not counted.
        CauseClass::Machine if cause.outcome() == Outcome::Stopped => Ok(true),
        CauseClass::Machine => {
            let failures = entry()
                .filter(|(_, c, _)| {
                    c.class() == CauseClass::Machine && c.outcome() == Outcome::Failed
                })
                .count();
            let at = ended_at + RETRY_DELAY_MS;
            if failures > MACHINE_RETRIES as usize {
                Err(spent)
            } else if now < at {
                Err(Why::RetryScheduled { at, after: cause })
            } else {
                Ok(true)
            }
        }
        CauseClass::HarnessWide => Ok(true),
        CauseClass::Agent | CauseClass::Operator => Err(spent),
    }
}

/// The gates, in their order (§8.5): the first that holds is the card's reason.
fn gate(
    s: &Snapshot,
    slots: &Slots,
    c: &Candidate,
    suspensions: &BTreeMap<&str, Suspension>,
    trials: &BTreeMap<&str, CardId>,
) -> Option<Why> {
    paused(s)
        .or_else(|| project_not_ready(c))
        .or_else(|| harness_unavailable(s, c))
        .or_else(|| harness_suspended(s, c, suspensions, trials))
        .or_else(|| sandbox_unavailable(s, c))
        .or_else(|| network_rule(s, c))
        .or_else(|| role_at_cap(slots, c))
        .or_else(|| board_at_cap(s, slots, c))
        .or_else(|| merge_queued(slots, c))
}

fn paused(s: &Snapshot) -> Option<Why> {
    s.settings.paused.then_some(Why::Paused)
}

fn project_not_ready(c: &Candidate) -> Option<Why> {
    let detail = c.facts.project_problem.clone()?;
    Some(Why::ProjectNotReady { detail })
}

fn harness_of<'a>(s: &'a Snapshot, id: &str) -> Option<&'a HarnessState> {
    s.harnesses.iter().find(|h| h.id == id)
}

fn harness_unavailable(s: &Snapshot, c: &Candidate) -> Option<Why> {
    let id = &c.role?.harness;
    let (reason, detail) = match harness_of(s, id) {
        Some(h) if h.available => return None,
        Some(h) => (h.reason.clone(), h.detail.clone()),
        None => (None, text::no_adapter()),
    };
    Some(Why::HarnessUnavailable { harness: id.clone(), reason, detail })
}

/// A suspended harness lets one card through, when its trial is due and none is going.
fn harness_suspended(
    s: &Snapshot,
    c: &Candidate,
    suspensions: &BTreeMap<&str, Suspension>,
    trials: &BTreeMap<&str, CardId>,
) -> Option<Why> {
    let id = c.role?.harness.as_str();
    let held = suspensions.get(id)?;
    let open = held.next_trial_at <= s.now
        && !trial_active(s, id)
        && trials.get(id).is_none_or(|card| *card == c.card().id);
    (!open).then(|| Why::HarnessSuspended {
        harness: id.into(),
        cause: held.cause,
        since: held.since,
        next_trial_at: held.next_trial_at,
    })
}

fn trial_active(s: &Snapshot, harness: &str) -> bool {
    s.active.iter().any(|r| r.trial && r.harness.as_deref() == Some(harness))
}

fn sandbox_unavailable(s: &Snapshot, c: &Candidate) -> Option<Why> {
    // A merge has no role that could do without.
    let enforced = c.role.is_none_or(|r| r.sandbox == SandboxMode::Enforced);
    (enforced && !s.sandbox.ok)
        .then(|| Why::SandboxUnavailable { detail: s.sandbox.detail.clone() })
}

fn network_rule(s: &Snapshot, c: &Candidate) -> Option<Why> {
    let role = c.role?;
    let needs = harness_of(s, &role.harness).is_some_and(|h| h.needs_network);
    (needs && role.network == Network::None)
        .then(|| Why::NetworkRule { role: role.name.clone(), harness: role.harness.clone() })
}

fn role_at_cap(slots: &Slots, c: &Candidate) -> Option<Why> {
    let role = c.role?;
    (slots.running(&role.name) >= role.max_instances as usize)
        .then(|| Why::RoleAtCap { role: role.name.clone(), cap: role.max_instances })
}

fn board_at_cap(s: &Snapshot, slots: &Slots, c: &Candidate) -> Option<Why> {
    let cap = s.settings.max_runs;
    (c.kind != RunKind::Merge && slots.board.len() >= cap as usize)
        .then(|| Why::BoardAtCap { cap, ahead: slots.board.clone() })
}

fn merge_queued(slots: &Slots, c: &Candidate) -> Option<Why> {
    if c.kind != RunKind::Merge {
        return None;
    }
    let (_, behind) = slots.merges.iter().find(|(project, _)| *project == c.card().project_id)?;
    Some(Why::MergeQueued { behind: *behind })
}

/// The card that gets the trial of each suspended harness: one that lost a run to the outage, else
/// the first in order, among those no other gate holds.
fn choose_trials<'a>(
    s: &Snapshot,
    slots: &Slots,
    candidates: &[Candidate<'a>],
    suspensions: &BTreeMap<&str, Suspension>,
) -> BTreeMap<&'a str, CardId> {
    let free = |c: &Candidate| {
        paused(s)
            .or_else(|| project_not_ready(c))
            .or_else(|| harness_unavailable(s, c))
            .or_else(|| sandbox_unavailable(s, c))
            .or_else(|| network_rule(s, c))
            .or_else(|| role_at_cap(slots, c))
            .is_none()
    };
    let lost =
        |c: &Candidate, harness: &str| {
            c.facts.runs.iter().find(|r| r.ended_at.is_some()).is_some_and(|r| {
                r.harness.as_deref() == Some(harness) && r.cause.is_some_and(is_loss)
            })
        };
    let mut trials: BTreeMap<&'a str, (bool, CardId)> = BTreeMap::new();
    for c in candidates {
        let Some(role) = c.role else { continue };
        let harness = role.harness.as_str();
        if !suspensions.contains_key(harness) || !free(c) {
            continue;
        }
        let this = (lost(c, harness), c.card().id);
        let chosen = trials.entry(harness).or_insert(this);
        if this.0 && !chosen.0 {
            *chosen = this;
        }
    }
    trials.into_iter().map(|(harness, (_, card))| (harness, card)).collect()
}

/// An end that says the harness, not the card, is in trouble.
fn is_loss(cause: EndCause) -> bool {
    matches!(cause, EndCause::HarnessAuth | EndCause::HarnessLimit | EndCause::HarnessError)
}

/// Derived from the harness's last ended runs, never stored (§8.3). `_now` plays no part: a reset
/// instant is believed when it was still to come at the loss, so that the trial's instant does not
/// move with the clock.
pub fn suspension(h: &HarnessState, _now: Timestamp) -> Option<Suspension> {
    // A stopped run counts for nothing.
    let ended: Vec<(&RunBrief, EndCause, Timestamp)> = h
        .recent
        .iter()
        .filter_map(|r| Some((r, r.cause?, r.ended_at?)))
        .filter(|(_, cause, _)| cause.outcome() != Outcome::Stopped)
        .collect();
    // A loss is lifted by a run that started after it, or by the user.
    let lifted_until = ended
        .iter()
        .filter(|(_, cause, _)| !is_loss(*cause))
        .map(|(run, _, _)| run.started_at)
        .chain(h.resumed_at)
        .max();
    let mut losses: Vec<_> = ended
        .into_iter()
        .filter(|(_, cause, at)| is_loss(*cause) && lifted_until.is_none_or(|until| *at > until))
        .collect();
    losses.sort_by_key(|(run, _, at)| Reverse((*at, run.id)));

    let &(newest, cause, last_at) = losses.first()?;
    let errors_in_a_row =
        losses.iter().take_while(|(_, c, _)| *c == EndCause::HarnessError).count();
    if cause == EndCause::HarnessError && errors_in_a_row < ERRORS_TO_SUSPEND {
        return None;
    }
    let count = u32::try_from(losses.len()).unwrap_or(u32::MAX);
    let back_off = TRIAL_FIRST_MS.saturating_mul(1 << (count - 1).min(16)).min(TRIAL_MAX_MS);
    let next_trial_at = match newest.reset_at {
        Some(reset) if reset > last_at => reset + TRIAL_MARGIN_MS,
        _ => last_at + back_off,
    };
    let since = losses.last().map_or(last_at, |(_, _, at)| *at);
    Some(Suspension { cause, since, losses: count, next_trial_at })
}

/// The review role that reads a card which names none (§7.3). `available` says whether a harness
/// is usable.
pub fn pick_reviewer(
    roles: &[Role],
    author_harness: Option<&str>,
    rule: CrossHarness,
    available: &dyn Fn(&str) -> bool,
) -> Result<String, Why> {
    let mut reviewers: Vec<&Role> =
        roles.iter().filter(|r| r.active && r.duty == Duty::Review).collect();
    reviewers.sort_by(|a, b| a.name.cmp(&b.name));
    if reviewers.is_empty() {
        return Err(Why::NoReviewer);
    }
    let other = |r: &&&Role| author_harness != Some(r.harness.as_str());
    let usable = |r: &&&Role| available(&r.harness);
    let first_usable = reviewers.iter().find(usable).or(reviewers.first());
    let chosen = match rule {
        CrossHarness::Off => reviewers.first(),
        CrossHarness::Prefer => reviewers.iter().find(|r| other(r) && usable(r)).or(first_usable),
        CrossHarness::Require => reviewers
            .iter()
            .find(|r| other(r) && usable(r))
            .or_else(|| reviewers.iter().find(other)),
    };
    chosen.map(|r| r.name.clone()).ok_or_else(|| Why::NoIndependentReviewer {
        author_harness: author_harness.unwrap_or_default().into(),
    })
}
