//! `wzdr harness …`.

use crate::text::{pick, tr};
use std::io::Write as _;

use clap::Subcommand;
use serde_json::{Value, json};
use wzdr_harness::{HarnessSet, HostEnv};

use super::{Context, each, encoded, field};
use crate::client::CliError;
use crate::serve;

#[derive(Subcommand)]
pub enum HarnessCommand {
    /// The harnesses the server knows, and their state
    List,
    /// Lift the suspension of a harness (the user)
    Resume {
        /// The harness's name
        id: String,
    },
    /// Log the tool's agents in, with the harness's own login
    Login {
        /// The harness's name
        id: String,
    },
}

pub fn run(context: &Context, command: HarnessCommand) -> Result<(), CliError> {
    match command {
        HarnessCommand::List => {
            let status = context.client()?.get("/api/dispatcher")?;
            context.out.show(&status["harnesses"], &|harnesses| {
                each(harnesses, pick("No harness.", "Aucun harnais."), line)
            });
            Ok(())
        }
        HarnessCommand::Resume { id } => {
            let path = format!("/api/harnesses/{}/resume", encoded(&id));
            context.send("POST", &path, &json!({}), &|_| {
                tr!("{id} is tried again.", "{id} est de nouveau essayé.")
            })
        }
        HarnessCommand::Login { id } => login(&id),
    }
}

pub(super) fn line(harness: &Value) -> String {
    let state = match harness["available"] == true {
        true => pick("available", "disponible"),
        false => pick("unavailable", "indisponible"),
    };
    let mut line = format!(
        "{} · {state} · {} {}",
        field(harness, "id"),
        field(harness, "version"),
        field(harness, "detail")
    );
    if !harness["suspension"].is_null() {
        line.push_str(pick(" · suspended", " · suspendu"));
    }
    line
}

/// What an adapter is shown of this machine, as the server's engine shows it.
pub(super) fn host(id: &str) -> Result<HostEnv, CliError> {
    let config = serve::read_config()?;
    let configured = config.harness.get(id);
    let self_exe = std::env::current_exe().map_err(serve::no_path)?;
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect());
    Ok(HostEnv {
        home: serve::home(),
        self_exe,
        path: path.unwrap_or_default(),
        program_override: configured.and_then(|c| c.program.clone()),
        auth_mode: configured.and_then(|c| c.auth.clone()),
    })
}

/// Whether the adapter of `id` has a login of its own to run.
pub(super) fn has_login(id: &str) -> bool {
    let harnesses = HarnessSet::standard(serve::fake_harness());
    let Some(adapter) = harnesses.get(id) else { return false };
    host(id).is_ok_and(|host| adapter.login(&host).is_some())
}

/// In the foreground, on this terminal: no server is needed.
pub(super) fn login(id: &str) -> Result<(), CliError> {
    let harnesses = HarnessSet::standard(serve::fake_harness());
    let adapter = harnesses.get(id).ok_or_else(|| {
        CliError::refused(tr!(
            "there is no harness `{id}`: there is {}",
            "il n'y a pas de harnais `{id}` : il y a {}",
            harnesses.ids().join(", ")
        ))
    })?;
    let host = host(id)?;
    let Some(spec) = adapter.login(&host) else {
        let probe = adapter.probe(&host);
        return Err(CliError::refused(match probe.available {
            true => tr!("this harness has no login", "ce harnais n'a pas de connexion"),
            false => tr!(
                "`{id}` cannot be logged in: {}",
                "impossible de connecter `{id}` : {}",
                probe.detail
            ),
        }));
    };
    // Hermes runs its `model` screen only while no provider is chosen: the key it asks for is then
    // one the agents' sandbox will hold, and it is said only when that screen opens.
    if spec.args.iter().any(|arg| arg.contains("\"$@\" model")) {
        let said = tr!(
            "{id} asks for a provider's key: the one you give is one the agents' sandbox will hold.",
            "{id} demande la clé d'un fournisseur : celle que vous donnez sera dans le bac à sable des agents."
        );
        let _ = writeln!(std::io::stderr(), "{said}");
    }
    let status = std::process::Command::new(&spec.program)
        .args(&spec.args)
        .envs(spec.env.iter().map(|(name, value)| (name, value)))
        .status()
        .map_err(|e| {
            let program = spec.program.display();
            CliError::refused(tr!(
                "cannot start {program}: {e}",
                "impossible de lancer {program} : {e}"
            ))
        })?;
    match status.success() {
        true => Ok(()),
        false => Err(CliError::refused(tr!(
            "the login of `{id}` ended with {status}",
            "la connexion de `{id}` s'est terminée avec {status}"
        ))),
    }
}
