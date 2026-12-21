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

use super::{Context, encoded, field, harness, project, role, status};
use crate::client::{CliError, not_json};
use crate::serve::{self, command};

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
        line.push_str(&tr!(" — to do: {fix}", " — à faire : {fix}"));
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
    Err(incomplete())
}

pub fn run(context: &Context, args: &SetupArgs) -> Result<(), CliError> {
    if args.status {
        let body = context.client()?.get_raw("/api/setup")?;
        let state: Value = serde_json::from_str(&body).map_err(not_json)?;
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
        free_port(&talk)?;
        serve::start_detached(None)?;
    }
    let first = state(context)?;
    unused_lead(args, &first)?;
    if first["complete"] == true {
        context.out.show(&first, &|_| {
            tr!(
                "The installation is complete: nothing to ask.",
                "L'installation est complète : rien à demander."
            )
        });
        return Ok(());
    }
    if !converses {
        return conclude(context, &first);
    }

    say(&tr!(
        "The installation, step by step. An empty answer takes the default in brackets.",
        "L'installation, étape par étape. Une réponse vide prend la valeur entre crochets."
    ));
    // A server reads `config.toml` at its start: what is written before the loop is read by the one
    // the lead's step starts again, else by the restart the end of the loop asks for.
    let mut stale = tools(&talk)?;
    for id in wzdr_core::setup::STEPS {
        // Each step reads the board as the one before left it.
        let now = state(context)?;
        let this = step(&now, id);
        match id {
            "sandbox" | "git" if this["done"] != true => {
                say(&format!("{id}: {}", field(this, "detail")));
                if id == "sandbox" {
                    say(&tr!(
                        "Without a sandbox the roles that ask for one do not start. A role runs \
                         without it by your own choice: `{}`.",
                        "Sans bac à sable, les rôles qui en demandent un ne démarrent pas. Un rôle \
                         tourne sans lui si vous le choisissez : `{}`.",
                        command("wzdr role set <name> --sandbox off")
                    ));
                } else {
                    say(&tr!(
                        "Install git, then run `{}` again.",
                        "Installez git, puis relancez `{}`.",
                        command("wzdr setup")
                    ));
                }
            }
            "lead" if this["done"] != true => stale &= !lead(context, &talk, args)?,
            "agents" => agents(context, &talk, args, this["done"] == true)?,
            "roles" if this["done"] != true => roles(context, &talk)?,
            "project" if this["done"] != true => project_step(context, &talk, args)?,
            _ => {}
        }
    }
    if stale {
        let why = tr!(
            "The tools you chose are read by the server at its start",
            "Les outils choisis sont lus par le serveur à son démarrage"
        );
        reload(context, &talk, &why)?;
    }
    let last = state(context)?;
    context.out.show(&last, &human);
    advice(&talk);
    if last["complete"] == true {
        return Ok(());
    }
    Err(incomplete())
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
            command("wzdr stop")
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

/// What the user does next: the page, whole with its token, and the home of this session.
fn advice(talk: &Talk) {
    if let Some(info) = serve::server_info() {
        let page = format!("http://127.0.0.1:{}/", info.port);
        let token = std::fs::read_to_string(serve::home().join("token")).unwrap_or_default();
        let token = token.trim();
        if token.is_empty() {
            say(&tr!(
                "The page: {page} — its token: `{}`.",
                "La page : {page} — son jeton : `{}`.",
                command("wzdr token")
            ));
        } else {
            let address = format!("{page}#token={token}");
            say(&tr!(
                "The page, to open in your browser (this machine only): {address}",
                "La page, à ouvrir dans votre navigateur (cette machine seulement) : {address}"
            ));
            if let Some(opener) = opener()
                && !talk.yes
                && talk.confirm(
                    pick(
                        "Open it in your browser now?",
                        "L'ouvrir maintenant dans le navigateur ?",
                    ),
                    true,
                )
                && let Err(error) = open(&opener, &address)
            {
                say(&tr!(
                    "The browser did not open ({error}): copy the address above.",
                    "Le navigateur ne s'est pas ouvert ({error}) : copiez l'adresse ci-dessus."
                ));
            }
        }
    }
    if !serve::home_is_default() {
        say(&tr!(
            "This is not the default home: in this shell, `export WZDR_HOME={}` makes every `wzdr` \
             command reach this server.",
            "Ce n'est pas le dossier par défaut : dans ce terminal, `export WZDR_HOME={}` fait que chaque \
             commande `wzdr` atteint ce serveur.",
            serve::shell_word(&serve::home().to_string_lossy())
        ));
    }
    if serve::read_config().is_ok_and(|config| config.lead.harness == "hermes") {
        say(&tr!(
            "Hermes runs a hook of its configuration once you accepted it. To let the lead's \
             session hear the board, add to `config.yaml` in your Hermes home:\n\n    hooks:\n      \
             pre_llm_call:\n        - command: {}\n",
            "Hermes lance un hook de sa configuration une fois que vous l'avez accepté. Pour que la \
             session du lead entende le tableau, ajoutez à `config.yaml` dans votre dossier Hermes :\n\n    \
             hooks:\n      pre_llm_call:\n        - command: {}\n",
            command("wzdr lead hook turn --format hermes")
        ));
    }
}

/// The program that opens an address in the user's browser: `$BROWSER`, else the desktop's own — and
/// only where a desktop is (a session with no display has none to open).
fn opener() -> Option<PathBuf> {
    if let Some(browser) = std::env::var_os("BROWSER").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(browser));
    }
    let (name, display) = if cfg!(target_os = "macos") {
        ("open", true)
    } else {
        let shown = ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
        ("xdg-open", shown)
    };
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).map(|dir| dir.join(name)).find(|file| file.is_file());
    found.filter(|_| display)
}

/// The opener, started away from this terminal: it is not waited for.
fn open(opener: &Path, address: &str) -> Result<(), String> {
    let mut child = std::process::Command::new(opener)
        .arg(address)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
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
            command("wzdr setup")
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
    let restarted = reload(context, talk, &why)?;
    if restarted {
        say(&step_line(step(&state(context)?, "lead")));
    }
    Ok(restarted)
}

/// A server reads `config.toml` at its start: start it again, on the port it had, unless a run is
/// active — then the two commands to give later. Whether it was started again.
fn reload(context: &Context, talk: &Talk, why: &str) -> Result<bool, CliError> {
    let later = || {
        say(&tr!(
            "To make the server read it, when no run is active:\n    {}\n    {}",
            "Pour que le serveur le lise, quand aucune passe ne tourne :\n    {}\n    {}",
            command("wzdr stop"),
            command("wzdr serve --detach")
        ));
    };
    let running = harnesses(context)?["running"].as_u64().unwrap_or(0);
    if running > 0 {
        say(&tr!(
            "{running} run(s) are active: the server is not started again now.",
            "{running} passe(s) en cours : le serveur n'est pas redémarré maintenant."
        ));
        later();
        return Ok(false);
    }
    if !talk.confirm(&tr!("{why}: start it again?", "{why} : le redémarrer ?"), true) {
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
                command("wzdr setup")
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
                command(&format!("wzdr harness login {id}"))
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
            command("wzdr harness login <id>")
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
/// proposed as read-only mounts and written to `config.toml`. Whether the server must read it again.
fn tools(talk: &Talk) -> Result<bool, CliError> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut config = serve::read_config()?;
    let mounted: Vec<String> = config.sandbox.mount.iter().map(|m| m.path.clone()).collect();
    let found: Vec<String> = status::toolchains(home.as_deref())
        .into_iter()
        .filter(|path| !mounted.contains(path))
        .collect();
    if found.is_empty() {
        return Ok(false);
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
            command("wzdr doctor")
        ));
        return Ok(false);
    }
    for path in found {
        config.sandbox.mount.push(wzdr_core::config::MountConfig { path, access: "ro".to_owned() });
    }
    serve::write_config(&config)?;
    say(&tr!(
        "The mounts are written to config.toml.",
        "Les montages sont écrits dans config.toml."
    ));
    Ok(true)
}

/// The author a commit of this repository would carry: said when git would guess it, and the two
/// commands that settle it asked for here.
fn identity(talk: &Talk, root: &Path) {
    if status::git_identity(root).is_some() {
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
    match status::set_git_identity(root, &name, &email) {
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
        command("wzdr init")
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
    match project::register(context, &root, None, None) {
        Ok(body) => {
            let registered: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            say(&project::line(&registered));
            identity(talk, &root);
        }
        Err(error) => say(&tr!(
            "The project was not registered: {error}\n{later}",
            "Le projet n'a pas été enregistré : {error}\n{later}"
        )),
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

#[cfg(test)]
mod tests {
    use super::*;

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
