//! The state of an installation (plan I3 §12.1): six steps, each done or not, read from facts the
//! engine gathers. Nothing is stored: an installation is complete because it is, and a login that
//! expires makes `agents` undone again.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{Project, Role, SandboxMode};
use crate::ports::{HarnessInfo, HarnessReason};
use crate::snapshot::SandboxState;
use crate::text::harness_words;

/// The steps, in the order they can be done.
pub const STEPS: [&str; 6] = ["sandbox", "git", "lead", "agents", "roles", "project"];

/// What the engine read of the machine and the board.
#[derive(Debug, Clone)]
pub struct SetupFacts<'a> {
    pub sandbox: &'a SandboxState,
    /// `git` runs, or why it does not.
    pub git: Result<(), String>,
    pub harnesses: &'a [HarnessInfo],
    /// What `[lead] harness` says.
    pub lead_harness: &'a str,
    pub roles: &'a [Role],
    pub projects: &'a [Project],
}

/// A harness and why it cannot run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HarnessProblem {
    pub harness: String,
    pub reason: Option<HarnessReason>,
    /// The probe's words, as they came.
    pub detail: String,
}

/// An active role whose harness cannot run it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RoleHarness {
    pub role: String,
    pub harness: String,
}

/// What is missing from a step, as a code: a page or a command line writes it in its own language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum SetupWhy {
    Sandbox { detail: String },
    Git { detail: String },
    LeadUnavailable { problem: HarnessProblem },
    LeadUnknown { harness: String },
    NoAgentHarness { problems: Vec<HarnessProblem> },
    RolesWithoutHarness { roles: Vec<RoleHarness> },
    NoProject,
}

impl SetupWhy {
    pub fn sentence(&self, french: bool) -> String {
        let words =
            |p: &HarnessProblem| harness_words(p.reason.as_ref(), &p.harness, &p.detail, french);
        match self {
            SetupWhy::Sandbox { detail } | SetupWhy::Git { detail } => detail.clone(),
            SetupWhy::LeadUnavailable { problem } => {
                format!("{}: {}", problem.harness, words(problem))
            }
            SetupWhy::LeadUnknown { harness } if french => {
                format!("il n'y a pas de harnais `{harness}`")
            }
            SetupWhy::LeadUnknown { harness } => format!("there is no harness `{harness}`"),
            SetupWhy::NoAgentHarness { problems } => problems
                .iter()
                .map(|p| format!("{}: {}", p.harness, words(p)))
                .collect::<Vec<_>>()
                .join("; "),
            SetupWhy::RolesWithoutHarness { roles } => {
                let list = roles
                    .iter()
                    .map(|r| format!("{} ({})", r.role, r.harness))
                    .collect::<Vec<_>>()
                    .join(", ");
                if french {
                    format!("aucun harnais pour : {list}")
                } else {
                    format!("no harness for: {list}")
                }
            }
            SetupWhy::NoProject if french => "aucun projet".into(),
            SetupWhy::NoProject => "no project yet".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SetupStep {
    pub id: String,
    pub done: bool,
    /// What the step found, in English.
    pub detail: String,
    /// What is missing, when the step is not done.
    pub why: Option<SetupWhy>,
    /// The commands that settle it, each runnable as it is; none when the step is done or when no
    /// command does it.
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SetupState {
    pub complete: bool,
    pub steps: Vec<SetupStep>,
}

fn done(id: &str, detail: String) -> SetupStep {
    SetupStep { id: id.to_owned(), done: true, detail, why: None, commands: Vec::new() }
}

fn undone(id: &str, why: SetupWhy, commands: Vec<String>) -> SetupStep {
    SetupStep {
        id: id.to_owned(),
        done: false,
        detail: why.sentence(false),
        why: Some(why),
        commands,
    }
}

fn problem(harness: &HarnessInfo) -> HarnessProblem {
    HarnessProblem {
        harness: harness.id.clone(),
        reason: harness.reason.clone(),
        detail: harness.detail.clone(),
    }
}

fn login(id: &str) -> String {
    format!("wzdr harness login {id}")
}

fn needs_login(harness: &HarnessInfo) -> bool {
    harness.reason.as_ref().is_some_and(HarnessReason::login_settles)
}

fn sandbox(facts: &SetupFacts) -> SetupStep {
    let active: Vec<&Role> = facts.roles.iter().filter(|role| role.active).collect();
    let asked = active.iter().any(|role| role.sandbox == SandboxMode::Enforced);
    if facts.sandbox.ok {
        return done("sandbox", "the self-test passes".into());
    }
    if !asked {
        return done("sandbox", "no active role asks for a sandbox".into());
    }
    let why = SetupWhy::Sandbox { detail: facts.sandbox.detail.clone() };
    undone("sandbox", why, vec!["wzdr doctor".into()])
}

fn git(facts: &SetupFacts) -> SetupStep {
    match &facts.git {
        Ok(()) => done("git", "git runs".into()),
        Err(why) => undone("git", SetupWhy::Git { detail: why.clone() }, Vec::new()),
    }
}

fn lead(facts: &SetupFacts) -> SetupStep {
    let id = facts.lead_harness;
    let setup = vec!["wzdr setup".to_owned()];
    match facts.harnesses.iter().find(|harness| harness.id == id) {
        Some(harness) if harness.version.is_some() => {
            let version = harness.version.clone().unwrap_or_default();
            done("lead", format!("{id} {version}"))
        }
        Some(harness) => {
            undone("lead", SetupWhy::LeadUnavailable { problem: problem(harness) }, setup)
        }
        None => undone("lead", SetupWhy::LeadUnknown { harness: id.to_owned() }, setup),
    }
}

fn agents(facts: &SetupFacts) -> SetupStep {
    let available: Vec<&str> =
        facts.harnesses.iter().filter(|h| h.available).map(|h| h.id.as_str()).collect();
    if available.is_empty() {
        let problems = facts.harnesses.iter().map(problem).collect();
        let commands =
            facts.harnesses.iter().filter(|h| needs_login(h)).map(|h| login(&h.id)).collect();
        return undone("agents", SetupWhy::NoAgentHarness { problems }, commands);
    }
    done("agents", available.join(", "))
}

fn roles(facts: &SetupFacts) -> SetupStep {
    let usable = |id: &str| facts.harnesses.iter().any(|h| h.id == id && h.available);
    let stuck: Vec<&Role> =
        facts.roles.iter().filter(|role| role.active && !usable(&role.harness)).collect();
    if stuck.is_empty() {
        return done("roles", "every active role has its harness".into());
    }
    // Move a role onto a harness that runs; with none, log in the one it is on.
    let mut commands: Vec<String> = Vec::new();
    for role in &stuck {
        let moves: Vec<String> = facts
            .harnesses
            .iter()
            .filter(|h| h.available)
            .map(|h| format!("wzdr role set {} --harness {}", role.name, h.id))
            .collect();
        if moves.is_empty() {
            let own = facts.harnesses.iter().filter(|h| h.id == role.harness && needs_login(h));
            commands.extend(own.map(|h| login(&h.id)));
        }
        commands.extend(moves);
    }
    let mut seen = std::collections::BTreeSet::new();
    commands.retain(|command| seen.insert(command.clone()));
    let roles = stuck
        .iter()
        .map(|r| RoleHarness { role: r.name.clone(), harness: r.harness.clone() })
        .collect();
    undone("roles", SetupWhy::RolesWithoutHarness { roles }, commands)
}

fn project(facts: &SetupFacts) -> SetupStep {
    let open = facts.projects.iter().filter(|project| project.archived_at.is_none()).count();
    if open > 0 {
        return done("project", format!("{open} project(s)"));
    }
    undone("project", SetupWhy::NoProject, vec!["wzdr init".into()])
}

/// The six steps in the order of `STEPS`; complete when each is done.
pub fn state(facts: &SetupFacts) -> SetupState {
    let steps =
        vec![sandbox(facts), git(facts), lead(facts), agents(facts), roles(facts), project(facts)];
    SetupState { complete: steps.iter().all(|s| s.done), steps }
}
