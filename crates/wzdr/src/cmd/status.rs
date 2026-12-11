//! `wzdr status`, `wzdr doctor` and `wzdr token`.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use wzdr_harness::HarnessSet;
use wzdr_sandbox::{backend_name, detect, self_test};

use super::{Context, each, field, harness, instant};
use crate::client::CliError;
use crate::serve;

/// The folders a toolchain keeps under the user's home, which an agent may need to read.
const TOOLCHAINS: [&str; 6] =
    [".cargo/bin", ".rustup", ".nvm", ".volta", ".pyenv", ".local/share/pnpm"];

/// The one command made of two routes: its document holds both bodies.
pub fn status(context: &Context) -> Result<(), CliError> {
    let client = context.client()?;
    let health = client.get("/api/health")?;
    let dispatcher = client.get("/api/dispatcher")?;
    context.out.show(&json!({"health": health, "dispatcher": dispatcher}), &report);
    Ok(())
}

fn report(status: &Value) -> String {
    let (health, board) = (&status["health"], &status["dispatcher"]);
    let sandbox = &board["sandbox"];
    let lead = &board["lead"];
    let state = |ok: bool, yes: &'static str, no: &'static str| if ok { yes } else { no };
    [
        format!(
            "wzdr {} · schema {} · started {}",
            field(health, "version"),
            field(health, "schema"),
            instant(&health["started_at"])
        ),
        format!(
            "dispatcher: {} · {} of {} runs",
            state(board["paused"] == true, "paused", "running"),
            field(board, "running"),
            field(board, "max_runs")
        ),
        format!(
            "sandbox: {} · {} {}",
            field(sandbox, "backend"),
            state(sandbox["ok"] == true, "ok", "failing"),
            field(sandbox, "detail")
        ),
        format!(
            "lead: {}, {} · {} notices pending",
            state(lead["present"] == true, "present", "absent"),
            state(lead["armed"] == true, "watching", "not watching"),
            field(lead, "pending")
        ),
        each(&board["harnesses"], "no harness", harness::line),
    ]
    .join("\n")
}

/// What this machine gives, without a server: the exit says whether the sandbox runs.
pub fn doctor(context: &Context) -> Result<(), CliError> {
    let backend = detect();
    let tested = self_test(&backend).map_err(|e| e.to_string());
    // No repository is touched: the one `git` run outside `wzdr-git`.
    let git = Command::new("git").arg("--version").output().ok();
    let git = git
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned());
    let harnesses = HarnessSet::standard(serve::fake_harness());
    let probes = harnesses
        .ids()
        .into_iter()
        .filter_map(|id| harnesses.get(id).map(|adapter| (id, adapter)))
        .map(|(id, adapter)| {
            let probe = adapter.probe(&harness::host(id)?);
            Ok(json!({
                "id": id,
                "available": probe.available,
                "version": probe.version,
                "detail": probe.detail,
            }))
        })
        .collect::<Result<Vec<Value>, CliError>>()?;
    let mounts = toolchains(std::env::var_os("HOME").map(PathBuf::from).as_deref());
    let document = json!({
        "sandbox": {
            "backend": backend_name(&backend),
            "ok": tested.is_ok(),
            "detail": tested.as_ref().err().cloned().unwrap_or_default(),
            "experimental": experimental(backend_name(&backend)).is_some(),
        },
        "git": git,
        "harnesses": probes,
        "mounts": mounts,
    });
    context.out.show(&document, &diagnosis);
    tested.map_err(CliError::refused)
}

/// What `doctor` says of a backend nobody has verified: the plan (§12.6, P5) ships macOS as experimental.
fn experimental(backend: &str) -> Option<&'static str> {
    (backend == "seatbelt").then_some(
        "macOS support is experimental: the seatbelt profile has not been verified on a Mac",
    )
}

/// The toolchains found under `home`, as the paths `config.toml` takes.
fn toolchains(home: Option<&Path>) -> Vec<String> {
    let Some(home) = home else { return Vec::new() };
    let found = TOOLCHAINS.iter().filter(|folder| home.join(folder).is_dir());
    found.map(|folder| format!("~/{folder}")).collect()
}

fn diagnosis(document: &Value) -> String {
    let sandbox = &document["sandbox"];
    let state = match sandbox["ok"] == true {
        true => "the self-test passes".to_owned(),
        false => format!("the self-test fails: {}", field(sandbox, "detail")),
    };
    let mut text = vec![
        format!("sandbox: {} · {state}", field(sandbox, "backend")),
        match document["git"].is_null() {
            true => "git: not found".to_owned(),
            false => field(document, "git"),
        },
        each(&document["harnesses"], "no harness", harness::line),
    ];
    if sandbox["experimental"] == true {
        let backend = field(sandbox, "backend");
        text.insert(1, experimental(&backend).unwrap_or_default().to_owned());
    }
    let mounts: Vec<&str> =
        document["mounts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !mounts.is_empty() {
        text.push("\nToolchains found. For agents to use them, add to config.toml:".to_owned());
        for path in mounts {
            text.push(format!("[[sandbox.mount]]\npath = \"{path}\"\naccess = \"ro\""));
        }
    }
    text.join("\n")
}

pub fn token(context: &Context) -> Result<(), CliError> {
    let path = serve::home().join("token");
    let token = std::fs::read_to_string(&path).map_err(|e| {
        CliError::refused(format!("no token yet: start the server once ({}: {e})", path.display()))
    })?;
    context.out.show(&json!({"token": token.trim()}), &|token| field(token, "token"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(backend: &str) -> Value {
        json!({
            "sandbox": {"backend": backend, "ok": true, "detail": "",
                        "experimental": experimental(backend).is_some()},
            "git": "git version 2", "harnesses": [], "mounts": [],
        })
    }

    #[test]
    fn doctor_says_macos_is_experimental_and_linux_is_not() {
        assert!(diagnosis(&document("seatbelt")).contains("experimental"));
        assert!(!diagnosis(&document("bubblewrap")).contains("experimental"));
        assert_eq!(document("seatbelt")["sandbox"]["experimental"], true);
        assert_eq!(document("bubblewrap")["sandbox"]["experimental"], false);
    }
}
