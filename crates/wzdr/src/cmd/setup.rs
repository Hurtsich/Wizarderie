//! `wzdr setup`: the state of the installation, and the assistant that makes it complete (plan I3
//! §12.1, §12.2). The assistant is a conversation on the terminal — one question at a time, each with
//! its default, each step ending on the line that proves it — and changes the board through the routes
//! of the commands it names, with the user's token, so every change is the user's in the journal.

use crate::text::{french, pick, tr};
use std::io::{IsTerminal as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::FileTypeExt as _;
use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::{Value, json};
use wzdr_core::setup::SetupStep;

use super::{Context, encoded, field, harness, open, project, role, status};
use crate::client::{CliError, not_json};
use crate::serve;

/// How many times a question is asked again after an answer it does not know.
const TRIES: usize = 3;

/// Marker written in `<home>` once the user answered the one-time cross-harness review question
/// in `wzdr setup` (including `keep`), so it is never asked again.
const REVIEW_OFFERED_MARKER: &str = "setup-review-offered";

/// Event id of the last role move `wzdr setup` made when fewer than two harnesses were usable, so
/// forced moves do not count as a user choice for cross-harness review.
const REVIEW_MOVED_EVENT_MARKER: &str = "setup-review-moved-event";

mod repair;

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

/// One line a step: a mark, the step, what it found or what is missing, and what to run.
fn step_line(step: &Value) -> String {
    let Ok(step) = serde_json::from_value::<SetupStep>(step.clone()) else {
        return field(step, "id");
    };
    let found = step.why.as_ref().map_or_else(|| step.detail.clone(), |why| why.sentence(french()));
    let mut line = format!("[{}] {} — {found}", if step.done { "x" } else { " " }, step.id);
    if !step.commands.is_empty() {
        let commands =
            step.commands.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ");
        line.push_str(&tr!(" — to do: {commands}", " — à faire : {commands}"));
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
    say_config_pending(context);
    context.out.show(state, &human);
    if state["complete"] == true {
        return Ok(());
    }
    Err(incomplete())
}

pub fn run(context: &Context, args: &SetupArgs) -> Result<(), CliError> {
    let named =
        context.url.is_some() || std::env::var("WZDR_URL").is_ok_and(|url| !url.trim().is_empty());
    if args.status {
        if !named && serve::server_info().is_none() {
            return Err(CliError::Unreachable(tr!(
                "no server is running: run `wzdr setup` to start one and set up the installation",
                "aucun serveur ne tourne : lancez `wzdr setup` pour en démarrer un et configurer l'installation"
            )));
        }
        let body = context.client()?.get_raw("/api/setup")?;
        let state: Value = serde_json::from_str(&body).map_err(not_json)?;
        context.out.body(&body, &human)?;
        say_config_pending(context);
        return conclude_quietly(&state);
    }
    let talk = Talk { yes: args.yes, echo: !std::io::stdin().is_terminal() };
    let converses = args.yes || input_present();
    // A server is started by an assistant that will ask, never by a reading, and never when the
    // user gave an address: that one is the user's to answer.
    if converses && !named && !serve::answers() {
        free_port(&talk)?;
        serve::start_detached(None)?;
    }
    if converses {
        // A server that runs since before a repair still holds what it saw then.
        harnesses_fresh(context)?;
    }
    let first = state(context)?;
    unused_lead(args, &first)?;
    if first["complete"] == true {
        if converses && !talk.yes {
            offer_cross_harness_review(context, &talk)?;
        }
        // What an interrupted run of the assistant wrote and no server has read yet.
        match converses {
            true => reload_if_pending(context, &talk)?,
            false => say_config_pending(context),
        }
        lead_summary();
        roles_summary(context)?;
        context.out.show(&first, &|_| {
            tr!(
                "The installation is complete: nothing to ask.",
                "L'installation est complète : rien à demander."
            )
        });
        return Ok(());
    }
    // Said once, before the steps: the commands the assistant prints after it are bare.
    home_to_export();
    // Whether the sandbox runs, whatever the roles ask of it: without one, no tool is proposed.
    let sandbox = harnesses(context)?["sandbox"].clone();
    let blocked = step(&first, "sandbox")["done"] != true;
    if blocked {
        sandbox_failure(&sandbox);
        return conclude(context, &first);
    }
    if !converses {
        return conclude(context, &first);
    }

    say(&tr!(
        "The installation, step by step. An empty answer takes the default in brackets.",
        "L'installation, étape par étape. Une réponse vide prend la valeur entre crochets."
    ));
    if sandbox["ok"] == true {
        tools(&talk)?;
    }
    // The lead's step offers a restart itself: what was answered there is not asked again.
    let mut asked = false;
    for id in wzdr_core::setup::STEPS {
        // Each step reads the board as the one before left it.
        let now = state(context)?;
        let this = step(&now, id);
        match id {
            "git" if this["done"] != true => {
                say(&format!("{id}: {}", field(this, "detail")));
                say(&tr!(
                    "Install git, then run `{}` again.",
                    "Installez git, puis relancez `{}`.",
                    "wzdr setup"
                ));
            }
            "lead" if this["done"] != true => asked = lead(context, &talk, args)?,
            "lead" => lead_summary(),
            "agents" => agents(context, &talk, args, this["done"] == true)?,
            "roles" if this["done"] != true => roles(context, &talk)?,
            "roles" => {
                if !talk.yes {
                    offer_cross_harness_review(context, &talk)?;
                }
                roles_summary(context)?;
            }
            "project" if this["done"] != true => project_step(context, &talk, args)?,
            _ => {}
        }
    }
    // The server is asked, not this run's memory: an earlier one may have written and been stopped.
    if !asked {
        reload_if_pending(context, &talk)?;
    }
    let last = state(context)?;
    context.out.show(&last, &human);
    advice(context, &talk);
    if last["complete"] == true {
        return Ok(());
    }
    Err(incomplete())
}

/// The step `sandbox` left undone: the cause, the gesture that repairs it, and the way on. Nothing
/// else is asked: what the next steps propose is of no use to agents that cannot start.
fn sandbox_failure(sandbox: &Value) {
    say(&format!("sandbox: {}", field(sandbox, "detail")));
    say(&repair::advice(cfg!(target_os = "macos"), &wzdr_sandbox::detect()));
    say(&tr!(
        "Then run `{}` again: it takes up from this step.",
        "Puis relancez `{}` : il reprend à cette étape.",
        "wzdr setup"
    ));
    say(&tr!(
        "Without a sandbox the roles that ask for one do not start. A role runs without it by your \
         own choice: `{}`.",
        "Sans bac à sable, les rôles qui en demandent un ne démarrent pas. Un rôle tourne sans lui \
         si vous le choisissez : `{}`.",
        "wzdr role set <name> --sandbox off"
    ));
}

/// The line that makes the next commands reach this home, when it is not the default one.
fn home_to_export() {
    if serve::home_is_default() {
        return;
    }
    say(&tr!(
        "This is not the default home: in this shell, `export WZDR_HOME={}` first, and the \
         commands below reach this server.",
        "Ce n'est pas le dossier par défaut : dans ce terminal, faites d'abord \
         `export WZDR_HOME={}`, et les commandes ci-dessous atteignent ce serveur.",
        serve::shell_word(&serve::home().to_string_lossy())
    ));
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
        say(&tr!(
            "--lead {named} was not used: the lead is `{current}`. To change it, set `harness` under \
             `[lead]` in {}, then `{}` and start again.",
            "--lead {named} n'a pas servi : le lead est `{current}`. Pour le changer, posez `harness` \
             sous `[lead]` dans {}, puis `{}` et recommencez.",
            serve::home().join("config.toml").display(),
            serve::command("wzdr stop")
        ));
    }
    Ok(())
}

/// `--status`'s own exit, once its state is printed.
fn conclude_quietly(state: &Value) -> Result<(), CliError> {
    if state["complete"] == true {
        return Ok(());
    }
    Err(incomplete())
}

fn incomplete() -> CliError {
    CliError::refused(tr!("the installation is not complete", "l'installation n'est pas complète"))
}

/// What the user does next: the page, and how to open it signed in. No token is written anywhere.
fn advice(context: &Context, talk: &Talk) {
    if let Some(info) = serve::server_info() {
        let page = format!("http://127.0.0.1:{}/", info.port);
        say(&tr!(
            "The page (this machine only): {page} — `wzdr open` opens it, signed in.",
            "La page (cette machine seulement) : {page} — `wzdr open` l'ouvre, déjà connecté."
        ));
        if let Some(opener) = open::opener()
            && !talk.yes
            && talk.confirm(
                pick("Open it in your browser now?", "L'ouvrir maintenant dans le navigateur ?"),
                true,
            )
        {
            match open::sign_in(context) {
                Ok(signed) => {
                    let opened = open::launch(&opener, &signed.address());
                    say(&signed.words(Some(&opened)));
                }
                Err(error) => say(&error.to_string()),
            }
        }
    }
    if serve::read_config().is_ok_and(|config| config.lead.harness == "hermes") {
        say(&tr!(
            "Hermes runs a hook of its configuration once you accepted it. To let the lead's \
             session hear the board, add to `config.yaml` in your Hermes home:\n\n    hooks:\n      \
             pre_llm_call:\n        - command: {}\n",
            "Hermes lance un hook de sa configuration une fois que vous l'avez accepté. Pour que la \
             session du lead entende le tableau, ajoutez à `config.yaml` dans votre dossier Hermes :\n\n    \
             hooks:\n      pre_llm_call:\n        - command: {}\n",
            serve::command("wzdr lead hook turn --format hermes")
        ));
    }
}

/// The configured port, when another server holds it: said, and another is proposed — a second home
/// on the default port is the usual cause.
fn free_port(talk: &Talk) -> Result<(), CliError> {
    let mut config = serve::read_config()?;
    let port = config.server.port;
    if port == 0 || std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
        return Ok(());
    }
    let holder = if serve::healthy(port) {
        pick(
            "another wzdr server holds it — the one of another home",
            "un autre serveur wzdr le tient — celui d'un autre dossier",
        )
    } else {
        pick("another program holds it", "un autre programme le tient")
    };
    say(&tr!(
        "Port {port} (`[server] port` of {}) is taken: {holder}. This home needs a port of its own, \
         or the home of that server is the one you wanted: then `export WZDR_HOME=<its folder>` \
         and run `wzdr setup` again.",
        "Le port {port} (`[server] port` de {}) est pris : {holder}. Ce dossier a besoin d'un port à \
         lui, ou bien c'est le dossier de ce serveur que vous vouliez : alors \
         `export WZDR_HOME=<son dossier>` et relancez `wzdr setup`.",
        serve::home().join("config.toml").display()
    ));
    let other = std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map(|address| address.port())
        .map_err(|e| {
            CliError::refused(tr!(
                "no free port to propose: {e}",
                "aucun port libre à proposer : {e}"
            ))
        })?;
    let question =
        tr!("Give this home port {other} instead?", "Donner plutôt le port {other} à ce dossier ?");
    if !talk.confirm(&question, true) {
        return Err(CliError::refused(tr!(
            "port {port} is taken: change `[server] port` in {}, or use the home of that server",
            "le port {port} est pris : changez `[server] port` dans {}, ou prenez le dossier de ce serveur",
            serve::home().join("config.toml").display()
        )));
    }
    config.server.port = other;
    serve::write_config(&config)?;
    say(&tr!(
        "`[server] port = {other}` is written to config.toml.",
        "`[server] port = {other}` est écrit dans config.toml."
    ));
    Ok(())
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
            say(&format!("{question} [{shown}] — {} (--yes)", answer_shown(default)));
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
                None => {
                    say(&tr!("`{answer}` is not an answer.", "`{answer}` n'est pas une réponse."))
                }
            }
        }
        let taken = if default.is_empty() { pick("none", "aucune") } else { answer_shown(default) };
        say(&tr!("Taking the default: {taken}.", "Valeur par défaut retenue : {taken}."));
        default.to_owned()
    }

    fn confirm(&self, question: &str, default: bool) -> bool {
        let shown = if default { pick("Y/n", "O/n") } else { pick("y/N", "o/N") };
        let valid = |answer: &str| yes_or_no(answer, french()).map(str::to_owned);
        self.ask(question, shown, if default { "yes" } else { "no" }, &valid) == "yes"
    }
}

/// `yes` or `no` as typed; in French the French words are answers too.
fn yes_or_no(answer: &str, french: bool) -> Option<&'static str> {
    match answer.to_lowercase().as_str() {
        "y" | "yes" => Some("yes"),
        "o" | "oui" if french => Some("yes"),
        "n" | "no" => Some("no"),
        "non" if french => Some("no"),
        _ => None,
    }
}

/// Whether the answer to « which harness? » leaves the role where it is.
fn keeps(answer: &str, french: bool) -> bool {
    matches!(answer, "keep" | "n" | "no") || french && matches!(answer, "garder" | "non")
}

/// An answer as the reader is shown it: the values the questions work on stay English.
fn answer_shown(value: &str) -> &str {
    match value {
        "yes" => pick("yes", "oui"),
        "no" => pick("no", "non"),
        "keep" => pick("keep", "garder"),
        other => other,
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
fn lead(context: &Context, talk: &Talk, args: &SetupArgs) -> Result<bool, CliError> {
    let dispatcher = harnesses(context)?;
    say(&tr!("The harnesses on this machine:", "Les harnais de cette machine :"));
    for harness in dispatcher["harnesses"].as_array().into_iter().flatten() {
        say(&format!("  {}", harness::line(harness)));
    }
    let present = ids(&dispatcher, installed);
    if present.is_empty() {
        say(&tr!(
            "None is installed. Install the one you work with, then run `{}` again.",
            "Aucun n'est installé. Installez celui avec lequel vous travaillez, puis relancez `{}`.",
            "wzdr setup"
        ));
        return Ok(false);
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
            return Err(CliError::Usage(tr!(
                "`{id}` is not an installed harness: {}",
                "`{id}` n'est pas un harnais installé : {}",
                present.join(", ")
            )));
        }
        None => {
            let question = pick(
                "Which harness is your own, the lead's?",
                "Quel harnais est le vôtre, celui du lead ?",
            );
            talk.ask(question, &default, &default, &|answer| {
                present.iter().find(|id| id.as_str() == answer).cloned()
            })
        }
    };
    if chosen == config.lead.harness {
        return Ok(false);
    }
    config.lead.harness.clone_from(&chosen);
    serve::write_config(&config)?;
    say(&tr!(
        "`[lead] harness = \"{chosen}\"` is written to config.toml.",
        "`[lead] harness = \"{chosen}\"` est écrit dans config.toml."
    ));

    let why = tr!("The server reads it at its start", "Le serveur le lit à son démarrage");
    if reload(context, talk, &why)? {
        say(&step_line(step(&state(context)?, "lead")));
    }
    Ok(true)
}

/// What the server says of its `config.toml`: `None` when it is the one it read, or when it does not
/// say (no right to read it). `Some(error)` when the file changed.
fn config_pending(context: &Context) -> Option<Value> {
    let view = context.client().ok()?.get("/api/config").ok()?;
    (view["changed"] == true).then_some(view)
}

/// Says that the server has not read `config.toml` as it is, and what to do.
fn say_config_pending(context: &Context) {
    if let Some(view) = config_pending(context) {
        say(&pending_line(&view));
    }
}

/// The sentence of a changed file, for the assistant and `doctor`.
pub(super) fn pending_line(view: &Value) -> String {
    match view["error"].as_str() {
        Some(error) => tr!(
            "config.toml changed since the server started, and it cannot be read: {error}. Fix it \
             before the server is started again.",
            "config.toml a changé depuis le démarrage du serveur, et il ne se lit pas : {error}. \
             Corrigez-le avant de redémarrer le serveur."
        ),
        None => tr!(
            "config.toml changed since the server started: it still runs on the old one until \
             `{}` then `{}`.",
            "config.toml a changé depuis le démarrage du serveur : il tourne encore sur l'ancien \
             jusqu'à `{}` puis `{}`.",
            "wzdr stop",
            "wzdr serve --detach"
        ),
    }
}

/// Starts the server again when it has not read `config.toml` as it is. A file that cannot be read,
/// or the server of another home, is only said.
fn reload_if_pending(context: &Context, talk: &Talk) -> Result<(), CliError> {
    let Some(view) = config_pending(context) else { return Ok(()) };
    let ours = serve::home().join("config.toml").display().to_string();
    if !view["error"].is_null() || view["path"] != ours.as_str() {
        say(&pending_line(&view));
        return Ok(());
    }
    let why = tr!(
        "config.toml changed since the server started",
        "config.toml a changé depuis le démarrage du serveur"
    );
    reload(context, talk, &why)?;
    Ok(())
}

/// A server reads `config.toml` at its start: start it again, on the port it had, unless a run is
/// active — then the two commands to give later. Whether it was started again.
fn reload(context: &Context, talk: &Talk, why: &str) -> Result<bool, CliError> {
    let later = || {
        say(&tr!(
            "To make the server read it, when no run is active:\n    {}\n    {}",
            "Pour que le serveur le lise, quand aucune exécution ne tourne :\n    {}\n    {}",
            "wzdr stop",
            "wzdr serve --detach"
        ));
    };
    let running = harnesses(context)?["running"].as_u64().unwrap_or(0);
    if running > 0 {
        say(&tr!(
            "{running} run(s) are active: the server is not started again now.",
            "{running} exécution(s) en cours : le serveur n'est pas redémarré maintenant."
        ));
        later();
        return Ok(false);
    }
    if !talk.confirm(&tr!("{why}: start it again?", "{why} : le redémarrer ?"), true) {
        later();
        return Ok(false);
    }
    // A port changed in the file is one the restart below would not take: the server would be said
    // up to date and listen elsewhere than the file and the pages say. Left to the two commands.
    let moved = config_pending(context).is_some_and(|view| {
        serve::read_config()
            .is_ok_and(|read| view["config"]["server"]["port"] != u64::from(read.server.port))
    });
    if moved {
        later();
        return Ok(false);
    }
    // On the port it had: a server started on any free port must not come back on the configured one.
    serve::restart(serve::server_info().map(|info| info.port))?;
    Ok(true)
}

/// Step `agents`: the logins of the harnesses that are installed and not logged in for the tool.
fn agents(context: &Context, talk: &Talk, args: &SetupArgs, done: bool) -> Result<(), CliError> {
    let dispatcher = harnesses(context)?;
    let candidates = ids(&dispatcher, |h| installed(h) && !available(h));
    let candidates: Vec<String> =
        candidates.into_iter().filter(|id| harness::has_login(id)).collect();
    for id in &args.agents {
        if known(&dispatcher, id).is_none() {
            return Err(CliError::Usage(tr!(
                "there is no harness `{id}`",
                "il n'y a pas de harnais `{id}`"
            )));
        }
    }
    let named: Vec<&String> = args.agents.iter().collect();
    if candidates.is_empty() && named.is_empty() {
        if !done {
            say(&tr!(
                "No harness can be logged in: install one, then run `{}` again.",
                "Aucun harnais ne peut être connecté : installez-en un, puis relancez `{}`.",
                "wzdr setup"
            ));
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
            say(&tr!(
                "`{id}` is installed and not logged in for the tool; when you want it: `{}`.",
                "`{id}` est installé et non connecté pour l'outil ; quand vous le voudrez : `{}`.",
                format!("wzdr harness login {id}")
            ));
            false
        } else {
            talk.confirm(
                &tr!(
                    "Log the tool's agents in on {id}?",
                    "Connecter les agents de l'outil sur {id} ?"
                ),
                true,
            )
        };
        if !yes {
            continue;
        }
        if let Err(error) = harness::login(&id) {
            say(&tr!(
                "The login of `{id}` did not end well: {error}",
                "La connexion de `{id}` a mal fini : {error}"
            ));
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
        say(&tr!(
            "No harness is available for the agents: log one in first (`{}`).",
            "Aucun harnais n'est disponible pour les agents : connectez-en un d'abord (`{}`).",
            "wzdr harness login <id>"
        ));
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
                    tr!("is not installed ({})", "n'est pas installé ({})", field(probe, "detail"))
                }
                Some(probe) => {
                    tr!("is not usable: {}", "n'est pas utilisable : {}", field(probe, "detail"))
                }
                None => tr!(
                    "is not a harness this server knows",
                    "n'est pas un harnais que ce serveur connaît"
                ),
            };
            say(&format!("`{on}` {why}."));
        }
        say(&tr!(
            "The role `{name}` ({duty}) {}.",
            "Le rôle `{name}` ({duty}) {}.",
            role_phrase(&name, duty)
        ));
        let mut options = vec![target.clone()];
        options.extend(usable.iter().filter(|id| *id != target).cloned());
        let shown = tr!(
            "{}, or `keep` it on {on}",
            "{}, ou `garder` pour le laisser sur {on}",
            options.join(" / ")
        );
        let question = tr!("Which harness runs `{name}`?", "Quel harnais fait tourner `{name}` ?");
        let valid = |answer: &str| {
            let answer = answer.to_lowercase();
            if keeps(&answer, french()) {
                return Some("keep".to_owned());
            }
            options.iter().find(|id| id.as_str() == answer).cloned()
        };
        let chosen = talk.ask(&question, &shown, target, &valid);
        if chosen == "keep" {
            continue;
        }
        let mut changed = role.clone();
        changed["harness"] = json!(chosen);
        let saved = client.send("PUT", &format!("/api/roles/{}", encoded(&name)), &changed)?;
        if usable.len() < 2 && duty == "review" {
            record_setup_role_event(&client);
        }
        say(&role::line(&saved));
        moved_review |= duty == "review" && chosen != work;
    }
    let settings = client.get("/api/settings")?;
    if moved_review
        && settings["cross_harness"] != "require"
        && talk.confirm(
            pick(
                "Require a review on another harness than the work (`review.cross_harness`)?",
                "Exiger une relecture sur un autre harnais que celui du travail (`review.cross_harness`) ?",
            ),
            true,
        )
    {
        client.send("PUT", "/api/settings/review.cross_harness", &json!({"value": "require"}))?;
        say("review.cross_harness = require");
    }
    if !talk.yes {
        offer_cross_harness_review(context, talk)?;
    }
    Ok(())
}

fn lead_summary() {
    if let Ok(config) = serve::read_config() {
        let current = &config.lead.harness;
        say(&tr!(
            "lead: `{current}` — to change it, set `harness` under `[lead]` in {}, then `{}`.",
            "lead : `{current}` — pour le changer, posez `harness` sous `[lead]` dans {}, puis `{}`.",
            serve::home().join("config.toml").display(),
            serve::command("wzdr stop")
        ));
    }
}

fn review_offered_path() -> PathBuf {
    serve::home().join(REVIEW_OFFERED_MARKER)
}

fn mark_review_offered() {
    let _ = std::fs::write(review_offered_path(), "answered\n");
}

fn review_moved_event_path() -> PathBuf {
    serve::home().join(REVIEW_MOVED_EVENT_MARKER)
}

fn read_review_moved_event() -> i64 {
    std::fs::read_to_string(review_moved_event_path())
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

fn record_setup_role_event(client: &crate::client::Client) {
    let Ok(events) = client.get("/api/events?tail=1") else {
        return;
    };
    let Some(id) = events.as_array().and_then(|arr| arr.last()).and_then(|e| e["id"].as_i64())
    else {
        return;
    };
    if id > read_review_moved_event() {
        let _ = std::fs::write(review_moved_event_path(), format!("{id}\n"));
    }
}

/// Whether the user already settled the review-harness question: either in an earlier `wzdr setup`
/// (marker file, `keep` included), or by setting `review.cross_harness` or a review role's harness
/// after any forced move `wzdr setup` made when only one harness was usable.
fn review_choice_settled(
    client: &crate::client::Client,
    settings: &Value,
    review_names: &[String],
) -> Result<bool, CliError> {
    if review_offered_path().exists() || settings["cross_harness"] == "require" {
        return Ok(true);
    }
    let setting_events = client.get("/api/events?kind=setting.changed&actor=user&limit=100")?;
    if setting_events
        .as_array()
        .into_iter()
        .flatten()
        .any(|e| e["data"]["key"] == "review.cross_harness")
    {
        return Ok(true);
    }
    let after_event = read_review_moved_event();
    let role_events = client.get("/api/events?kind=role.saved&actor=user&limit=100")?;
    let role_chosen = role_events.as_array().into_iter().flatten().any(|e| {
        let id = e["id"].as_i64().unwrap_or(0);
        let name = e["data"]["name"].as_str().unwrap_or("");
        id > after_event
            && review_names.iter().any(|r| r == name)
            && !e["data"]["changes"]["harness"].is_null()
    });
    Ok(role_chosen)
}

/// Ask once "who reviews?" when at least two harnesses are usable and every active role shares the
/// same one, proposing the other harness. Remembers the answer (including `keep`).
fn offer_cross_harness_review(context: &Context, talk: &Talk) -> Result<bool, CliError> {
    if talk.yes {
        return Ok(false);
    }
    let client = context.client()?;
    let dispatcher = harnesses_fresh(context)?;
    let usable = ids(&dispatcher, available);
    if usable.len() < 2 {
        return Ok(false);
    }
    let all = client.get("/api/roles")?;
    let active: Vec<&Value> =
        all.as_array().into_iter().flatten().filter(|r| r["active"] == true).collect();
    if active.is_empty() {
        return Ok(false);
    }
    let shared = field(active[0], "harness");
    if !usable.contains(&shared) || active.iter().any(|r| field(r, "harness") != shared) {
        return Ok(false);
    }
    let reviews: Vec<&Value> = active.iter().copied().filter(|r| r["duty"] == "review").collect();
    if reviews.is_empty() {
        return Ok(false);
    }
    let review_names: Vec<String> = reviews.iter().map(|r| field(r, "name")).collect();
    let settings = client.get("/api/settings")?;
    if review_choice_settled(&client, &settings, &review_names)? {
        return Ok(false);
    }
    let Some(other) = usable.iter().find(|id| **id != shared).cloned() else {
        return Ok(false);
    };
    let mut options = vec![other.clone()];
    options.extend(usable.iter().filter(|id| **id != shared && **id != other).cloned());
    let shown = tr!(
        "{}, or `keep` it on {shared}",
        "{}, ou `garder` pour le laisser sur {shared}",
        options.join(" / ")
    );
    say(&tr!(
        "A second harness is usable (`{other}`), and every active role runs on `{shared}`.",
        "Un deuxième harnais est utilisable (`{other}`), et tous les rôles actifs tournent sur `{shared}`."
    ));
    let mut moved_review = false;
    for role in reviews {
        let name = field(role, "name");
        let question = tr!("Who reviews (`{name}`)?", "Qui relit (`{name}`) ?");
        let valid = |answer: &str| {
            let answer = answer.to_lowercase();
            if keeps(&answer, french()) {
                return Some("keep".to_owned());
            }
            options.iter().find(|id| id.as_str() == answer).cloned()
        };
        let chosen = talk.ask(&question, &shown, &other, &valid);
        if chosen == "keep" {
            continue;
        }
        let mut changed = role.clone();
        changed["harness"] = json!(chosen);
        let saved = client.send("PUT", &format!("/api/roles/{}", encoded(&name)), &changed)?;
        say(&role::line(&saved));
        moved_review |= chosen != shared;
    }
    mark_review_offered();
    if moved_review
        && settings["cross_harness"] != "require"
        && talk.confirm(
            pick(
                "Require a review on another harness than the work (`review.cross_harness`)?",
                "Exiger une relecture sur un autre harnais que celui du travail (`review.cross_harness`) ?",
            ),
            true,
        )
    {
        client.send("PUT", "/api/settings/review.cross_harness", &json!({"value": "require"}))?;
        say("review.cross_harness = require");
    }
    Ok(true)
}

/// When every active role already runs on a usable harness, report the current review choice and
/// how to change it without asking or modifying anything.
fn roles_summary(context: &Context) -> Result<(), CliError> {
    let client = context.client()?;
    let all = client.get("/api/roles")?;
    let settings = client.get("/api/settings")?;
    let cross = field(&settings, "cross_harness");
    let other_cross = if cross == "require" { "prefer" } else { "require" };
    for role in all.as_array().into_iter().flatten() {
        if role["active"] != true || role["duty"] != "review" {
            continue;
        }
        let name = field(role, "name");
        let on = field(role, "harness");
        say(&tr!(
            "review: `{name}` on `{on}` (`review.cross_harness = {cross}`) — to change it: `{}` and `{}`.",
            "relecture : `{name}` sur `{on}` (`review.cross_harness = {cross}`) — pour la changer : `{}` et `{}`.",
            format!("wzdr role set {name} --harness <id>"),
            format!("wzdr setting set review.cross_harness {other_cross}")
        ));
    }
    Ok(())
}

/// What a role is for, in a phrase: the user chooses a harness for something they know.
fn role_phrase(name: &str, duty: &str) -> &'static str {
    match (name, duty) {
        ("worker", _) => pick(
            "does the cards you give it: it changes the code in its own copy of the repository",
            "fait les cartes que vous lui donnez : il change le code dans sa propre copie du dépôt",
        ),
        ("researcher", _) => pick(
            "investigates a question and writes its findings on the card, without changing your code",
            "enquête sur une question et écrit ce qu'il trouve sur la carte, sans changer votre code",
        ),
        ("qc", _) | (_, "review") => pick(
            "reviews what the others delivered and says approve or changes — it is better done by another harness than the one that did the work",
            "relit ce que les autres ont livré et dit approve ou changes — mieux vaut un autre harnais que celui qui a fait le travail",
        ),
        _ => pick("works on the cards you give it", "travaille sur les cartes que vous lui donnez"),
    }
}

/// What the tools of the project need in the sandbox: the toolchains found under the user's home,
/// proposed as read-only mounts and written to `config.toml`.
fn tools(talk: &Talk) -> Result<(), CliError> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut config = serve::read_config()?;
    let mounted: Vec<String> = config.sandbox.mount.iter().map(|m| m.path.clone()).collect();
    let found: Vec<String> = status::toolchains(home.as_deref())
        .into_iter()
        .filter(|path| !mounted.contains(path))
        .collect();
    if found.is_empty() {
        return Ok(());
    }
    say(&tr!(
        "Tools found on this machine: {}. The agents' sandbox sees none of your home unless a folder \
         is mounted, so a project that builds with them fails there.",
        "Outils trouvés sur cette machine : {}. Le bac à sable des agents ne voit rien de votre \
         dossier personnel sans montage : un projet qui se compile avec eux y échoue.",
        found.join(", ")
    ));
    let question = pick(
        "Mount them read-only in the sandbox (`[[sandbox.mount]]`)?",
        "Les monter en lecture seule dans le bac à sable (`[[sandbox.mount]]`) ?",
    );
    if !talk.confirm(question, true) {
        say(&tr!(
            "Later, with `{}`: it lists what to add.",
            "Plus tard, avec `{}` : il liste ce qu'il faut ajouter.",
            "wzdr doctor"
        ));
        return Ok(());
    }
    for path in found {
        config.sandbox.mount.push(wzdr_core::config::MountConfig { path, access: "ro".to_owned() });
    }
    serve::write_config(&config)?;
    say(&tr!(
        "The mounts are written to config.toml.",
        "Les montages sont écrits dans config.toml."
    ));
    Ok(())
}

/// The author a commit of this repository would carry: said when git would guess it, and the two
/// commands that settle it asked for here.
fn identity(talk: &Talk, root: &Path) {
    if wzdr_git::identity(root).is_some() {
        return;
    }
    say(&tr!(
        "git has no name and email for {}: its commits would carry a guessed identity (user@host), \
         and the agents commit there.",
        "git n'a ni nom ni courriel pour {} : ses commits porteraient une identité devinée \
         (user@host), et les agents y commitent.",
        root.display()
    ));
    if talk.yes {
        say(&tr!(
            "Set them for this project: `git -C {} config user.name \"<name>\"` and `… user.email \
             <address>`.",
            "Posez-les pour ce projet : `git -C {} config user.name \"<nom>\"` et `… user.email \
             <adresse>`.",
            serve::shell_word(&root.to_string_lossy())
        ));
        return;
    }
    let valid = |answer: &str| Some(answer.to_owned());
    let later = pick("empty: later", "vide : plus tard");
    let question = pick("The name for this project's commits", "Le nom des commits de ce projet");
    let name = talk.ask(question, later, "", &valid);
    let email = talk.ask(pick("Its email", "Son courriel"), later, "", &valid);
    if name.is_empty() || email.is_empty() {
        say(&tr!(
            "Left as it is; `git config user.name` and `user.email` settle it any time.",
            "Laissé tel quel ; `git config user.name` et `user.email` le règlent à tout moment."
        ));
        return;
    }
    match wzdr_git::set_identity(root, &name, &email) {
        Ok(()) => say(&tr!(
            "`user.name` and `user.email` are set for {}.",
            "`user.name` et `user.email` sont posés pour {}.",
            root.display()
        )),
        Err(error) => {
            say(&tr!("git did not take them: {error}", "git ne les a pas pris : {error}"))
        }
    }
}

/// Step `project`: the repository of the folder, or the one the user names.
fn project_step(context: &Context, talk: &Talk, args: &SetupArgs) -> Result<(), CliError> {
    let later = &tr!(
        "To register one later, from its folder: `{}`.",
        "Pour en enregistrer un plus tard, depuis son dossier : `{}`.",
        "wzdr init"
    );
    let root = match (&args.repo, project::repository()) {
        (Some(path), _) => match project::repository_around(&expand(path)) {
            Some(root) => root,
            None => {
                return Err(CliError::Usage(tr!(
                    "`{}` is in no git repository",
                    "`{}` n'est dans aucun dépôt git",
                    path.display()
                )));
            }
        },
        (None, Some(here)) => {
            let question =
                tr!("Register {} as a project?", "Enregistrer {} comme projet ?", here.display());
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
                say(&tr!(
                    "This folder is in no repository, and `--repo` names none.",
                    "Ce dossier n'est dans aucun dépôt, et `--repo` n'en nomme aucun."
                ));
                String::new()
            } else {
                let question =
                    pick("The path of a repository of yours", "Le chemin d'un de vos dépôts");
                talk.ask(question, pick("empty: later", "vide : plus tard"), "", &valid)
            };
            if chosen.is_empty() {
                say(later);
                return Ok(());
            }
            PathBuf::from(chosen)
        }
    };
    let guess = guess_verify(&root);
    let verify = verify_command(talk, guess);
    match project::register(context, &root, None, verify.clone()) {
        Ok(body) => {
            let registered: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            say(&project::line(&registered));
            if verify.is_none() {
                unverified(&field(&registered, "slug"), guess);
            }
            identity(talk, &root);
        }
        Err(error) => say(&tr!(
            "The project was not registered: {error}\n{later}",
            "Le projet n'a pas été enregistré : {error}\n{later}"
        )),
    }
    Ok(())
}

/// The check command the repository at `root` plainly has: a `check` target of its Makefile, which is
/// the project saying so itself; else `cargo test` or the `test` script of `package.json`, when only
/// one of the two is there.
fn guess_verify(root: &Path) -> Option<&'static str> {
    let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
    let checks = |text: String| {
        text.lines().any(|line| {
            line.strip_prefix("check")
                .map(str::trim_start)
                .and_then(|rest| rest.strip_prefix(':'))
                .is_some_and(|rest| !rest.starts_with('='))
        })
    };
    if ["GNUmakefile", "makefile", "Makefile"].into_iter().find_map(read).is_some_and(checks) {
        return Some("make check");
    }
    let npm = read("package.json")
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|package| package["scripts"]["test"].as_str().map(str::to_owned))
        // What `npm init` writes is no test.
        .is_some_and(|script| !script.contains("no test specified"));
    match (root.join("Cargo.toml").is_file(), npm) {
        (true, false) => Some("cargo test"),
        (false, true) => Some("npm test"),
        _ => None,
    }
}

/// The check command of the project being registered; none with `--yes`, which asks nothing.
fn verify_command(talk: &Talk, guess: Option<&str>) -> Option<String> {
    if talk.yes {
        return None;
    }
    let question = pick(
        "The command that checks the project before a merge",
        "La commande qui vérifie le projet avant une fusion",
    );
    let question = match guess {
        Some(_) => tr!("{question} (`-`: none)", "{question} (`-` : aucune)"),
        None => question.to_owned(),
    };
    let shown = guess.unwrap_or_else(|| pick("empty: none", "vide : aucune"));
    let valid = |answer: &str| {
        let none = matches!(answer, "-" | "none") || french() && answer == "aucune";
        Some(if none { String::new() } else { answer.to_owned() })
    };
    let answer = talk.ask(&question, shown, guess.unwrap_or_default(), &valid);
    (!answer.is_empty()).then_some(answer)
}

/// Said of a project registered with no check command, with the command that gives it one.
fn unverified(slug: &str, guess: Option<&str>) {
    let command = guess.unwrap_or("<command>");
    say(&tr!(
        "No check command: cards are merged with no verification. To set one: \
         `wzdr project set {slug} --verify \"{command}\"`.",
        "Aucune commande de vérification : les cartes sont fusionnées sans vérification. Pour en \
         poser une : `wzdr project set {slug} --verify \"{command}\"`."
    ));
}

/// `~/…` as the user's home folder.
fn expand(path: &Path) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_command_is_proposed_only_when_the_repository_leaves_no_doubt() {
        let guessed = |files: &[(&str, &str)]| {
            let dir = tempfile::tempdir().expect("a folder");
            for (name, text) in files {
                std::fs::write(dir.path().join(name), text).expect("written");
            }
            guess_verify(dir.path())
        };
        let cargo = ("Cargo.toml", "[package]");
        let npm = ("package.json", r#"{"scripts":{"test":"vitest"}}"#);
        let make = ("Makefile", "build:\n\tcc\ncheck: build\n\ttrue\n");
        assert_eq!(guessed(&[]), None);
        assert_eq!(guessed(&[cargo]), Some("cargo test"));
        assert_eq!(guessed(&[npm]), Some("npm test"));
        assert_eq!(guessed(&[cargo, npm]), None);
        assert_eq!(guessed(&[make, cargo, npm]), Some("make check"));
        assert_eq!(guessed(&[("Makefile", "checks:\n\ttrue\ncheck := 1\n")]), None);
        let unwritten = r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#;
        assert_eq!(guessed(&[("package.json", unwritten)]), None);
    }

    #[test]
    fn the_french_answers_are_read_in_french_only_and_the_english_ones_always() {
        for french in [false, true] {
            assert_eq!(yes_or_no("Y", french), Some("yes"));
            assert_eq!(yes_or_no("no", french), Some("no"));
            assert!(keeps("keep", french) && keeps("n", french));
        }
        assert_eq!(yes_or_no("O", true), Some("yes"));
        assert_eq!(yes_or_no("oui", true), Some("yes"));
        assert_eq!(yes_or_no("non", true), Some("no"));
        assert!(keeps("garder", true) && keeps("non", true));
        assert_eq!(yes_or_no("oui", false), None);
        assert!(!keeps("garder", false));
    }
}
