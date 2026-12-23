//! The state of an installation, by a table of facts (plan I3 §12.1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::model::*;
use wzdr_core::ports::{HarnessInfo, HarnessReason};
use wzdr_core::setup::{STEPS, SetupFacts, SetupState, SetupWhy, state};
use wzdr_core::snapshot::SandboxState;

fn harness(id: &str, installed: bool, logged_in: bool) -> HarnessInfo {
    HarnessInfo {
        id: id.into(),
        available: installed && logged_in,
        version: installed.then(|| "1.0.0".to_owned()),
        detail: if installed { "not signed in".into() } else { "not installed".into() },
        reason: match (installed, logged_in) {
            (false, _) => Some(HarnessReason::NotInstalled),
            (true, false) => Some(HarnessReason::NotSignedIn),
            (true, true) => None,
        },
        needs_network: true,
        suspension: None,
    }
}

fn role(name: &str, harness: &str, active: bool, sandbox: SandboxMode) -> Role {
    Role {
        name: name.into(),
        duty: Duty::Work,
        harness: harness.into(),
        model: None,
        effort: None,
        prompt: String::new(),
        skills: Vec::new(),
        max_instances: 1,
        network: Network::Host,
        sandbox,
        builtin: false,
        active,
    }
}

fn project(archived: bool) -> Project {
    Project {
        merge_mode: Default::default(),
        id: 1,
        slug: "demo".into(),
        name: "demo".into(),
        repo: "/srv/demo".into(),
        main_branch: "main".into(),
        verify_cmd: None,
        created_at: 0,
        archived_at: archived.then_some(1),
        description: String::new(),
        status: ProjectStatus::Active,
        spec_version: 0,
        builds_on: Vec::new(),
        used_by: Vec::new(),
    }
}

struct World {
    sandbox: SandboxState,
    git: Result<(), String>,
    harnesses: Vec<HarnessInfo>,
    roles: Vec<Role>,
    projects: Vec<Project>,
}

fn world() -> World {
    World {
        sandbox: SandboxState { ok: true, detail: String::new() },
        git: Ok(()),
        harnesses: vec![harness("claude-code", true, true)],
        roles: vec![role("worker", "claude-code", true, SandboxMode::Enforced)],
        projects: vec![project(false)],
    }
}

fn read(world: &World) -> SetupState {
    state(&SetupFacts {
        sandbox: &world.sandbox,
        git: world.git.clone(),
        harnesses: &world.harnesses,
        lead_harness: "claude-code",
        roles: &world.roles,
        projects: &world.projects,
    })
}

fn undone(state: &SetupState) -> Vec<&str> {
    state.steps.iter().filter(|s| !s.done).map(|s| s.id.as_str()).collect()
}

#[test]
fn t07_everything_there_is_complete_in_the_order_of_the_steps() {
    let state = read(&world());
    assert!(state.complete);
    let ids: Vec<&str> = state.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, STEPS);
    assert!(state.steps.iter().all(|s| s.commands.is_empty() && s.why.is_none()));
}

#[test]
fn t07_each_step_undone_alone_carries_its_code_and_commands() {
    let mut w = world();
    w.sandbox = SandboxState { ok: false, detail: "install bubblewrap".into() };
    let state = read(&w);
    assert_eq!(undone(&state), ["sandbox"]);
    assert_eq!(state.steps[0].why, Some(SetupWhy::Sandbox { detail: "install bubblewrap".into() }));
    assert_eq!(state.steps[0].commands, ["wzdr doctor"]);
    assert!(!state.complete);

    // No active role asks for a sandbox: the step is done without one.
    w.roles = vec![role("worker", "claude-code", true, SandboxMode::Off)];
    assert!(read(&w).complete);
    // A role that asks for one but is not active does not count either.
    w.roles = vec![role("worker", "claude-code", false, SandboxMode::Enforced)];
    assert!(read(&w).complete);

    let mut w = world();
    w.git = Err("git: not found".into());
    let state = read(&w);
    assert_eq!(undone(&state), ["git"]);
    // « install git » is no command: the page offers nothing to copy.
    assert!(state.steps[1].commands.is_empty());

    let mut w = world();
    w.harnesses = vec![];
    assert!(undone(&read(&w)).contains(&"lead"));
    assert_eq!(read(&w).steps[2].commands, ["wzdr setup"]);

    let mut w = world();
    w.projects = vec![project(true)];
    let state = read(&w);
    assert_eq!(undone(&state), ["project"]);
    assert_eq!(state.steps[5].why, Some(SetupWhy::NoProject));
    assert_eq!(state.steps[5].commands, ["wzdr init"]);
}

#[test]
fn t07_a_role_on_a_harness_that_is_not_available_names_the_role() {
    let mut w = world();
    w.harnesses = vec![harness("claude-code", true, true), harness("hermes", true, false)];
    w.roles = vec![
        role("worker", "claude-code", true, SandboxMode::Enforced),
        role("scout", "hermes", true, SandboxMode::Enforced),
        role("idle", "hermes", false, SandboxMode::Enforced),
    ];
    let state = read(&w);
    assert_eq!(undone(&state), ["roles"]);
    let step = &state.steps[4];
    assert!(step.detail.contains("scout"), "{}", step.detail);
    assert!(!step.detail.contains("idle"), "{}", step.detail);
    // One command for each harness that runs, each complete: no « or », no `<id>` to fill.
    assert_eq!(step.commands, ["wzdr role set scout --harness claude-code"]);
}

#[test]
fn t07_the_lead_installed_and_not_logged_in_for_agents() {
    let mut w = world();
    w.harnesses = vec![harness("claude-code", true, false), harness("hermes", true, true)];
    w.roles = vec![role("worker", "hermes", true, SandboxMode::Enforced)];
    let state = read(&w);
    // The lead's own login is the user's: installed is enough. Agents are served by the others.
    assert!(state.complete, "{state:?}");

    w.harnesses = vec![harness("claude-code", true, false)];
    w.roles = vec![];
    let state = read(&w);
    assert_eq!(undone(&state), ["agents"]);
    assert!(state.steps[2].done);
    assert_eq!(state.steps[3].commands, ["wzdr harness login claude-code"]);
}

#[test]
fn a_login_is_offered_only_where_one_settles_it_and_no_command_is_a_sentence() {
    let mut w = world();
    w.harnesses = vec![harness("claude-code", false, false), harness("hermes", true, false)];
    w.roles = vec![role("worker", "hermes", true, SandboxMode::Enforced)];
    let state = read(&w);
    // Not installed: logging in would settle nothing.
    assert_eq!(state.steps[3].commands, ["wzdr harness login hermes"]);
    // No harness runs: the role's own is the one to log in.
    assert_eq!(state.steps[4].commands, ["wzdr harness login hermes"]);
    for command in state.steps.iter().flat_map(|s| &s.commands) {
        assert!(!command.contains('<') && !command.contains(" or "), "{command}");
    }
    let why = state.steps[3].why.as_ref().unwrap().sentence(true);
    assert!(why.contains("claude-code: il n'est pas installé"), "{why}");
    assert!(why.contains("hermes: non connecté"), "{why}");
}
