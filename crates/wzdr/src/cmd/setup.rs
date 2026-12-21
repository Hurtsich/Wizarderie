//! `wzdr setup`: the state of the installation, and the assistant that makes it complete (plan I3
//! §12.1, §12.2). The assistant is a conversation on the terminal — one question at a time, each with
//! its default, each step ending on the line that proves it — and changes the board through the routes
//! of the commands it names, with the user's token, so every change is the user's in the journal.

use std::io::{IsTerminal as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::FileTypeExt as _;
use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::{Value, json};

use super::{Context, encoded, field, harness, project, role};
use crate::client::CliError;
use crate::serve;

/// How many times a question is asked again after an answer it does not know.
const TRIES: usize = 3;

#[derive(Args)]
pub struct SetupArgs {
    /// Print the six steps and exit 1 when the installation is not complete; starts no server
    #[arg(long, conflicts_with_all = ["yes", "lead", "agents", "repo"])]
    status: bool,
    /// Take every default without asking (a login is run only for the harnesses `--agents` names)
    #[arg(long)]
    yes: bool,
    /// Answer in advance which harness is the lead's
    #[arg(long, value_name = "ID")]
    lead: Option<String>,
    /// Answer in advance which harnesses to log the tool's agents in on
    #[arg(long, value_name = "ID", value_delimiter = ',')]
    agents: Vec<String>,
    /// Answer in advance which repository is the project
    #[arg(long, value_name = "PATH")]
    repo: Option<PathBuf>,
}

/// One line a step: a mark, the step, its detail, and what to do when it is not done.
fn step_line(step: &Value) -> String {
    let done = step["done"] == true;
    let mut line = format!(
        "[{}] {} — {}",
        if done { "x" } else { " " },
        field(step, "id"),
        field(step, "detail")
    );
    let fix = field(step, "fix");
    if !done && !fix.is_empty() {
        line.push_str(&format!(" — to do: {fix}"));
    }
    line
}

fn human(state: &Value) -> String {
    let steps: Vec<String> =
        state["steps"].as_array().into_iter().flatten().map(step_line).collect();
    steps.join("\n")
}

fn state(context: &Context) -> Result<Value, CliError> {
    context.client()?.get("/api/setup")
}

fn step<'a>(state: &'a Value, id: &str) -> &'a Value {
    state["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|step| step["id"] == id)
        .unwrap_or(&Value::Null)
}

/// What is told, on the error output: the conversation is not the command's result.
fn say(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

/// The state printed as a result, and the exit that says whether it is complete.
fn conclude(context: &Context, state: &Value) -> Result<(), CliError> {
    context.out.show(state, &human);
    if state["complete"] == true {
        return Ok(());
    }
    Err(CliError::refused("the installation is not complete"))
}

pub fn run(context: &Context, args: &SetupArgs) -> Result<(), CliError> {
    if args.status {
        let body = context.client()?.get_raw("/api/setup")?;
        let state: Value = serde_json::from_str(&body)
            .map_err(|e| CliError::Unreachable(format!("the server's answer is not JSON: {e}")))?;
        context.out.body(&body, &human)?;
        return conclude_quietly(&state);
    }
    let talk = Talk { yes: args.yes, echo: !std::io::stdin().is_terminal() };
    let converses = args.yes || input_present();
    // A server is started by an assistant that will ask, never by a reading, and never when the
    // user gave an address: that one is the user's to answer.
    let named =
        context.url.is_some() || std::env::var("WZDR_URL").is_ok_and(|url| !url.trim().is_empty());
    if converses && !named && !serve::answers() {
        serve::start_detached(None)?;
    }
    let first = state(context)?;
    unused_lead(args, &first)?;
    if first["complete"] == true {
        context.out.show(&first, &|_| "The installation is complete: nothing to ask.".to_owned());
        return Ok(());
    }
    if !converses {
        return conclude(context, &first);
    }

    say("The installation, step by step. An empty answer takes the default in brackets.");
    for id in wzdr_core::setup::STEPS {
        // Each step reads the board as the one before left it.
        let now = state(context)?;
        let this = step(&now, id);
        match id {
            "sandbox" | "git" if this["done"] != true => {
                say(&format!("{id}: {}", field(this, "detail")));
                if id == "sandbox" {
                    say("Without a sandbox the roles that ask for one do not start. A role runs \
                         without it by your own choice: `wzdr role set <name> --sandbox off`.");
                } else {
                    say("Install git, then run `wzdr setup` again.");
                }
            }
            "lead" if this["done"] != true => lead(context, &talk, args)?,
            "agents" => agents(context, &talk, args, this["done"] == true)?,
            "roles" if this["done"] != true => roles(context, &talk)?,
            "project" if this["done"] != true => project_step(context, &talk, args)?,
            _ => {}
        }
    }
    let last = state(context)?;
    context.out.show(&last, &human);
    advice();
    if last["complete"] == true {
        return Ok(());
    }
    Err(CliError::refused("the installation is not complete"))
}

/// `--lead` answers the step `lead` alone, which is asked only while it is undone: an answer that is
/// left aside is said.
fn unused_lead(args: &SetupArgs, state: &Value) -> Result<(), CliError> {
    let Some(named) = &args.lead else { return Ok(()) };
    if step(state, "lead")["done"] != true {
        return Ok(());
    }
    let current = serve::read_config()?.lead.harness;
    if *named != current {
        say(&format!(
            "--lead {named} was not used: the lead is `{current}`. To change it, set `harness` under \
             `[lead]` in {}, then `wzdr stop` and start again.",
            serve::home().join("config.toml").display()
        ));
    }
    Ok(())
}

/// `--status`'s own exit, once its state is printed.
fn conclude_quietly(state: &Value) -> Result<(), CliError> {
    if state["complete"] == true {
        return Ok(());
    }
    Err(CliError::refused("the installation is not complete"))
}

/// What the user does next: the page, and the lines their own configuration needs.
fn advice() {
    if let Some(info) = serve::server_info() {
        say(&format!(
            "The page: http://127.0.0.1:{}/ — its address with your token: `echo \
             \"http://127.0.0.1:{}/#token=$(wzdr token)\"`.",
            info.port, info.port
        ));
    }
    if serve::read_config().is_ok_and(|config| config.lead.harness == "hermes") {
        say("Hermes runs a hook of its configuration once you accepted it. To let the lead's \
             session hear the board, add to `config.yaml` in your Hermes home:\n\n    hooks:\n      \
             pre_llm_call:\n        - command: wzdr lead hook turn --format hermes\n");
    }
}

/// A terminal, a pipe or a file is an input somebody wrote answers on; `/dev/null`, closed, is none.
fn input_present() -> bool {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return true;
    }
    let Ok(fd) = stdin.as_fd().try_clone_to_owned() else { return false };
    std::fs::File::from(fd).metadata().is_ok_and(|meta| {
        let kind = meta.file_type();
        kind.is_file() || kind.is_fifo() || kind.is_socket()
    })
}

/// The questions: asked on the error output, answered on the input.
struct Talk {
    yes: bool,
    /// The input is not a terminal: nothing shows the answer, so the transcript does.
    echo: bool,
}

impl Talk {
    /// `question [shown]`, and the answer `valid` reads; an empty line takes `default`, and so does the
    /// third answer that is not one.
    fn ask(
        &self,
        question: &str,
        shown: &str,
        default: &str,
        valid: &dyn Fn(&str) -> Option<String>,
    ) -> String {
        if self.yes {
            say(&format!("{question} [{shown}] — {default} (--yes)"));
            return default.to_owned();
        }
        for _ in 0..TRIES {
            let mut stderr = std::io::stderr();
            let _ = write!(stderr, "{question} [{shown}] ");
            let _ = stderr.flush();
            let mut line = String::new();
            let read = std::io::stdin().read_line(&mut line).unwrap_or(0);
            let answer = line.trim();
            if self.echo || read == 0 {
                say(answer);
            }
            if answer.is_empty() {
                return default.to_owned();
            }
            match valid(answer) {
                Some(value) => return value,
                None => say(&format!("`{answer}` is not an answer.")),
            }
        }
        say(&format!("Taking the default: {}.", if default.is_empty() { "none" } else { default }));
        default.to_owned()
    }

    fn confirm(&self, question: &str, default: bool) -> bool {
        let shown = if default { "Y/n" } else { "y/N" };
        let valid = |answer: &str| match answer.to_lowercase().as_str() {
            "y" | "yes" => Some("yes".to_owned()),
            "n" | "no" => Some("no".to_owned()),
            _ => None,
        };
        self.ask(question, shown, if default { "yes" } else { "no" }, &valid) == "yes"
    }
}

fn harnesses(context: &Context) -> Result<Value, CliError> {
    context.client()?.get("/api/dispatcher")
}

/// The same, with the probes made again: after a login the answer kept before it is stale.
fn harnesses_fresh(context: &Context) -> Result<Value, CliError> {
    context.client()?.get("/api/dispatcher?fresh=true")
}

/// The harness the probe knows by `id`.
fn known<'a>(dispatcher: &'a Value, id: &str) -> Option<&'a Value> {
    dispatcher["harnesses"].as_array()?.iter().find(|harness| harness["id"] == id)
}

fn ids(dispatcher: &Value, wanted: impl Fn(&Value) -> bool) -> Vec<String> {
    let all = dispatcher["harnesses"].as_array().into_iter().flatten();
    all.filter(|harness| wanted(harness)).map(|harness| field(harness, "id")).collect()
}

fn installed(harness: &Value) -> bool {
    !harness["version"].is_null()
}

fn available(harness: &Value) -> bool {
    harness["available"] == true
}

/// Step `lead`: which harness is the user's own, written where the server reads it at its start.
fn lead(context: &Context, talk: &Talk, args: &SetupArgs) -> Result<(), CliError> {
    let dispatcher = harnesses(context)?;
    say("The harnesses on this machine:");
    for harness in dispatcher["harnesses"].as_array().into_iter().flatten() {
        say(&format!("  {}", harness::line(harness)));
    }
    let present = ids(&dispatcher, installed);
    if present.is_empty() {
        say("None is installed. Install the one you work with, then run `wzdr setup` again.");
        return Ok(());
    }
    let mut config = serve::read_config()?;
    let default = if present.contains(&config.lead.harness) {
        config.lead.harness.clone()
    } else {
        present[0].clone()
    };
    let chosen = match &args.lead {
        Some(id) if present.contains(id) => id.clone(),
        Some(id) => {
            return Err(CliError::Usage(format!(
                "`{id}` is not an installed harness: {}",
                present.join(", ")
            )));
        }
        None => talk.ask("Which harness is your own, the lead's?", &default, &default, &|answer| {
            present.iter().find(|id| id.as_str() == answer).cloned()
        }),
    };
    if chosen == config.lead.harness {
        return Ok(());
    }
    config.lead.harness.clone_from(&chosen);
    serve::write_config(&config)?;
    say(&format!("`[lead] harness = \"{chosen}\"` is written to config.toml."));

    let later = || {
        say(
            "To make the server read it, when no run is active:\n    wzdr stop\n    wzdr serve --detach",
        );
    };
    let running = dispatcher["running"].as_u64().unwrap_or(0);
    if running > 0 {
        say(&format!("{running} run(s) are active: the server is not started again now."));
        later();
        return Ok(());
    }
    if !talk.confirm("The server reads it at its start: start it again?", true) {
        later();
        return Ok(());
    }
    // On the port it had: a server started on any free port must not come back on the configured one.
    serve::restart(serve::server_info().map(|info| info.port))?;
    say(&step_line(step(&state(context)?, "lead")));
    Ok(())
}

/// Step `agents`: the logins of the harnesses that are installed and not logged in for the tool.
fn agents(context: &Context, talk: &Talk, args: &SetupArgs, done: bool) -> Result<(), CliError> {
    let dispatcher = harnesses(context)?;
    let candidates = ids(&dispatcher, |h| installed(h) && !available(h));
    let candidates: Vec<String> =
        candidates.into_iter().filter(|id| harness::has_login(id)).collect();
    for id in &args.agents {
        if known(&dispatcher, id).is_none() {
            return Err(CliError::Usage(format!("there is no harness `{id}`")));
        }
    }
    let named: Vec<&String> = args.agents.iter().collect();
    if candidates.is_empty() && named.is_empty() {
        if !done {
            say("No harness can be logged in: install one, then run `wzdr setup` again.");
        }
        return Ok(());
    }
    // The ones named come first, and are logged in without a question.
    let mut todo: Vec<(String, bool)> = args.agents.iter().map(|id| (id.clone(), true)).collect();
    todo.extend(
        candidates.iter().filter(|id| !args.agents.contains(id)).map(|id| (id.clone(), false)),
    );
    for (id, asked_for) in todo {
        let yes = if asked_for {
            true
        } else if talk.yes {
            say(&format!(
                "`{id}` is installed and not logged in for the tool; when you want it: \
                 `wzdr harness login {id}`."
            ));
            false
        } else {
            talk.confirm(&format!("Log the tool's agents in on {id}?"), true)
        };
        if !yes {
            continue;
        }
        if id == "hermes" {
            say(
                "Hermes asks for a provider's key: the one you give is one the agents' sandbox will hold.",
            );
        }
        if let Err(error) = harness::login(&id) {
            say(&format!("The login of `{id}` did not end well: {error}"));
            continue;
        }
        if let Some(probe) = known(&harnesses_fresh(context)?, &id) {
            say(&harness::line(probe));
        }
    }
    Ok(())
}

/// Step `roles`: each role without an available harness gets one, the review on another harness
/// than the work when there is one.
fn roles(context: &Context, talk: &Talk) -> Result<(), CliError> {
    let client = context.client()?;
    let dispatcher = harnesses_fresh(context)?;
    let usable = ids(&dispatcher, available);
    let Some(first) = usable.first() else {
        say(
            "No harness is available for the agents: log one in first (`wzdr harness login <id>`).",
        );
        return Ok(());
    };
    let lead = serve::read_config()?.lead.harness;
    let work = if usable.contains(&lead) { lead } else { first.clone() };
    let review = usable.iter().find(|id| **id != work).unwrap_or(&work).clone();
    let all = client.get("/api/roles")?;
    let mut moved_review = false;
    let mut explained = std::collections::BTreeSet::new();
    for role in all.as_array().into_iter().flatten() {
        let on = field(role, "harness");
        if role["active"] != true || usable.contains(&on) {
            continue;
        }
        let name = field(role, "name");
        let (duty, target) = match role["duty"].as_str() {
            Some("review") => ("review", &review),
            _ => ("work", &work),
        };
        // Said once a harness, and in the probe's own words: a move is never proposed unexplained.
        if explained.insert(on.clone()) {
            let why = match known(&dispatcher, &on) {
                Some(probe) if !installed(probe) => {
                    format!("is not installed ({})", field(probe, "detail"))
                }
                Some(probe) => format!("is not usable: {}", field(probe, "detail")),
                None => "is not a harness this server knows".to_owned(),
            };
            say(&format!("`{on}` {why}."));
        }
        let question = format!("Run the role `{name}` ({duty}) on {target}?");
        if !talk.confirm(&question, true) {
            continue;
        }
        let mut changed = role.clone();
        changed["harness"] = json!(target);
        let saved = client.send("PUT", &format!("/api/roles/{}", encoded(&name)), &changed)?;
        say(&role::line(&saved));
        moved_review |= duty == "review" && *target != work;
    }
    let settings = client.get("/api/settings")?;
    if moved_review
        && settings["cross_harness"] != "require"
        && talk.confirm(
            "Require a review on another harness than the work (`review.cross_harness`)?",
            true,
        )
    {
        client.send("PUT", "/api/settings/review.cross_harness", &json!({"value": "require"}))?;
        say("review.cross_harness = require");
    }
    Ok(())
}

/// Step `project`: the repository of the folder, or the one the user names.
fn project_step(context: &Context, talk: &Talk, args: &SetupArgs) -> Result<(), CliError> {
    let later = "To register one later, from its folder: `wzdr init`.";
    let root = match (&args.repo, project::repository()) {
        (Some(path), _) => match project::repository_around(&expand(path)) {
            Some(root) => root,
            None => {
                return Err(CliError::Usage(format!(
                    "`{}` is in no git repository",
                    path.display()
                )));
            }
        },
        (None, Some(here)) => {
            let question = format!("Register {} as a project?", here.display());
            if !talk.confirm(&question, true) {
                say(later);
                return Ok(());
            }
            here
        }
        (None, None) => {
            let valid = |answer: &str| {
                project::repository_around(&expand(Path::new(answer)))
                    .map(|root| root.display().to_string())
            };
            let chosen = if talk.yes {
                say("This folder is in no repository, and `--repo` names none.");
                String::new()
            } else {
                talk.ask("The path of a repository of yours", "empty: later", "", &valid)
            };
            if chosen.is_empty() {
                say(later);
                return Ok(());
            }
            PathBuf::from(chosen)
        }
    };
    match project::register(context, &root, None, None) {
        Ok(body) => {
            let registered: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            say(&project::line(&registered));
        }
        Err(error) => say(&format!("The project was not registered: {error}\n{later}")),
    }
    Ok(())
}

/// `~/…` as the user's home folder.
fn expand(path: &Path) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_owned(),
    }
}
