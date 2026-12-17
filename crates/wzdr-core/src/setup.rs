//! The state of an installation (plan I3 §12.1): six steps, each done or not, read from facts the
//! engine gathers. Nothing is stored: an installation is complete because it is, and a login that
//! expires makes `agents` undone again.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{Project, Role, SandboxMode};
use crate::ports::HarnessInfo;
use crate::snapshot::SandboxState;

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SetupStep {
    pub id: String,
    pub done: bool,
    pub detail: String,
    /// What to do when the step is not done; empty when it is.
    pub fix: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SetupState {
    pub complete: bool,
    pub steps: Vec<SetupStep>,
}

fn step(id: &str, done: bool, detail: String, fix: String) -> SetupStep {
    SetupStep { id: id.to_owned(), done, detail, fix: if done { String::new() } else { fix } }
}

fn sandbox(facts: &SetupFacts) -> SetupStep {
    let active: Vec<&Role> = facts.roles.iter().filter(|role| role.active).collect();
    let asked = active.iter().any(|role| role.sandbox == SandboxMode::Enforced);
    if facts.sandbox.ok {
        return step("sandbox", true, "the self-test passes".into(), String::new());
    }
    if !asked {
        return step("sandbox", true, "no active role asks for a sandbox".into(), String::new());
    }
    let detail = facts.sandbox.detail.clone();
    step("sandbox", false, detail.clone(), detail)
}

fn git(facts: &SetupFacts) -> SetupStep {
    match &facts.git {
        Ok(()) => step("git", true, "git runs".into(), String::new()),
        Err(why) => step("git", false, why.clone(), "install git".into()),
    }
}

fn lead(facts: &SetupFacts) -> SetupStep {
    let id = facts.lead_harness;
    let found = facts.harnesses.iter().find(|harness| harness.id == id);
    match found {
        Some(harness) if harness.version.is_some() => {
            let version = harness.version.clone().unwrap_or_default();
            step("lead", true, format!("{id} {version}"), String::new())
        }
        Some(harness) => step("lead", false, harness.detail.clone(), "wzdr setup".into()),
        None => step("lead", false, format!("there is no harness `{id}`"), "wzdr setup".into()),
    }
}

fn agents(facts: &SetupFacts) -> SetupStep {
    let available: Vec<&str> =
        facts.harnesses.iter().filter(|h| h.available).map(|h| h.id.as_str()).collect();
    if available.is_empty() {
        let why = facts
            .harnesses
            .iter()
            .map(|h| format!("{}: {}", h.id, h.detail))
            .collect::<Vec<_>>()
            .join("; ");
        let first = facts.harnesses.first().map_or("<id>", |h| h.id.as_str());
        return step("agents", false, why, format!("wzdr harness login {first}"));
    }
    step("agents", true, available.join(", "), String::new())
}

fn roles(facts: &SetupFacts) -> SetupStep {
    let stuck: Vec<String> = facts
        .roles
        .iter()
        .filter(|role| role.active)
        .filter(|role| !facts.harnesses.iter().any(|h| h.id == role.harness && h.available))
        .map(|role| format!("{} ({})", role.name, role.harness))
        .collect();
    if stuck.is_empty() {
        return step("roles", true, "every active role has its harness".into(), String::new());
    }
    let first = facts.roles.iter().find(|role| {
        role.active && !facts.harnesses.iter().any(|h| h.id == role.harness && h.available)
    });
    let fix = first.map_or_else(String::new, |role| {
        format!(
            "wzdr role set {} --harness <id>, or wzdr harness login {}",
            role.name, role.harness
        )
    });
    step("roles", false, format!("no harness for: {}", stuck.join(", ")), fix)
}

fn project(facts: &SetupFacts) -> SetupStep {
    let open = facts.projects.iter().filter(|project| project.archived_at.is_none()).count();
    if open > 0 {
        return step("project", true, format!("{open} project(s)"), String::new());
    }
    step("project", false, "no project yet".into(), "wzdr init, in a repository".into())
}

/// The six steps in the order of `STEPS`; complete when each is done.
pub fn state(facts: &SetupFacts) -> SetupState {
    let steps =
        vec![sandbox(facts), git(facts), lead(facts), agents(facts), roles(facts), project(facts)];
    SetupState { complete: steps.iter().all(|s| s.done), steps }
}
