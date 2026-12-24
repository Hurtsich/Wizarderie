//! `wzdr status`, `wzdr doctor` and `wzdr token`.

use crate::text::{pick, tr};
use std::path::{Path, PathBuf};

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
        tr!(
            "wzdr {} · schema {} · started {}",
            "wzdr {} · schéma {} · démarré {}",
            field(health, "version"),
            field(health, "schema"),
            instant(&health["started_at"])
        ),
        tr!(
            "dispatcher: {} · {} of {} runs",
            "dispatcher : {} · {} exécutions sur {}",
            state(
                board["paused"] == true,
                pick("paused", "en pause"),
                pick("running", "en marche")
            ),
            field(board, "running"),
            field(board, "max_runs")
        ),
        tr!(
            "sandbox: {} · {} {}",
            "bac à sable : {} · {} {}",
            field(sandbox, "backend"),
            state(sandbox["ok"] == true, "ok", pick("failing", "en échec")),
            field(sandbox, "detail")
        ),
        tr!(
            "lead: {}, {} · {} notices pending",
            "lead : {}, {} · {} avis en attente",
            state(lead["present"] == true, pick("present", "présent"), "absent"),
            state(
                lead["armed"] == true,
                pick("watching", "en veille"),
                pick("not watching", "sans veille")
            ),
            field(lead, "pending")
        ),
        each(&board["harnesses"], pick("no harness", "aucun harnais"), harness::line),
    ]
    .join("\n")
}

/// What this machine gives, without a server: the exit says whether the sandbox runs.
pub fn doctor(context: &Context) -> Result<(), CliError> {
    let backend = detect();
    let tested = self_test(&backend).map_err(|e| e.to_string());
    let git = wzdr_git::version();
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
    let mounted: Vec<String> = serve::read_config()
        .map(|config| config.sandbox.mount.into_iter().map(|m| m.path).collect())
        .unwrap_or_default();
    let mounts =
        unmounted_toolchains(std::env::var_os("HOME").map(PathBuf::from).as_deref(), &mounted);
    // The repository around the current folder, when there is one: its commits' author.
    let identity = super::project::repository().map(|root| {
        json!({"repository": root.display().to_string(), "set": wzdr_git::identity(&root).is_some()})
    });
    // Only a server knows what it read; without one, or without the right to ask, nothing is said.
    let config = match serve::answers() {
        true => context.client().ok().and_then(|client| client.get("/api/config").ok()),
        false => None,
    };
    let document = json!({
        "config": config.map(|view| json!({
            "path": view["path"],
            "changed": view["changed"],
            "error": view["error"],
        })),
        "sandbox": {
            "backend": backend_name(&backend),
            "ok": tested.is_ok(),
            "detail": tested.as_ref().err().cloned().unwrap_or_default(),
            "experimental": experimental(backend_name(&backend)).is_some(),
        },
        "git": git,
        "harnesses": probes,
        "mounts": mounts,
        "git_identity": identity,
    });
    context.out.show(&document, &diagnosis);
    tested.map_err(CliError::refused)
}

/// What `doctor` says of a backend nobody has verified: the plan (§12.6, P5) ships macOS as experimental.
fn experimental(backend: &str) -> Option<&'static str> {
    (backend == "seatbelt").then_some(pick(
        "macOS support is experimental: the seatbelt profile has not been verified on a Mac",
        "la prise en charge de macOS est expérimentale : le profil seatbelt n'a pas été vérifié sur un Mac",
    ))
}

/// The toolchains found under `home`, as the paths `config.toml` takes.
pub(super) fn toolchains(home: Option<&Path>) -> Vec<String> {
    let Some(home) = home else { return Vec::new() };
    let found = TOOLCHAINS.iter().filter(|folder| home.join(folder).is_dir());
    found.map(|folder| format!("~/{folder}")).collect()
}

/// The toolchains found under `home` that are not already listed in `mounted`.
pub(super) fn unmounted_toolchains(home: Option<&Path>, mounted: &[String]) -> Vec<String> {
    let expanded: Vec<PathBuf> = mounted
        .iter()
        .map(|p| match (p.strip_prefix("~/"), home) {
            (Some(rest), Some(h)) => h.join(rest),
            _ => PathBuf::from(p),
        })
        .collect();
    toolchains(home)
        .into_iter()
        .filter(|path| {
            let full = match (path.strip_prefix("~/"), home) {
                (Some(rest), Some(h)) => h.join(rest),
                _ => PathBuf::from(path),
            };
            !mounted.contains(path) && !expanded.contains(&full)
        })
        .collect()
}

fn diagnosis(document: &Value) -> String {
    let sandbox = &document["sandbox"];
    let state = match sandbox["ok"] == true {
        true => tr!("the self-test passes", "l'auto-test passe"),
        false => {
            tr!("the self-test fails: {}", "l'auto-test échoue : {}", field(sandbox, "detail"))
        }
    };
    let mut text = vec![
        tr!("sandbox: {} · {state}", "bac à sable : {} · {state}", field(sandbox, "backend")),
        match document["git"].is_null() {
            true => tr!("git: not found", "git : introuvable"),
            false => field(document, "git"),
        },
        each(&document["harnesses"], pick("no harness", "aucun harnais"), harness::line),
    ];
    if sandbox["experimental"] == true {
        let backend = field(sandbox, "backend");
        text.insert(1, experimental(&backend).unwrap_or_default().to_owned());
    }
    if document["config"]["changed"] == true {
        text.push(super::setup::pending_line(&document["config"]));
    }
    let identity = &document["git_identity"];
    if identity["set"] == false {
        let root = field(identity, "repository");
        text.push(tr!(
            "git identity: none for {root} — its commits would carry a guessed one (user@host), \
             the agents' too. Set it: `git -C {} config user.name \"<name>\"` and `… user.email \
             <address>` (`{}` asks for them).",
            "identité git : aucune pour {root} — ses commits en porteraient une devinée (user@host), \
             ceux des agents aussi. Posez-la : `git -C {} config user.name \"<nom>\"` et `… user.email \
             <adresse>` (`{}` les demande).",
            serve::shell_word(&root),
            serve::command("wzdr setup")
        ));
    }
    let mounts: Vec<&str> =
        document["mounts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !mounts.is_empty() {
        text.push(tr!(
            "\nToolchains found. For agents to use them, add to config.toml (`wzdr setup` writes them):",
            "\nOutils trouvés. Pour que les agents s'en servent, ajoutez à config.toml (`wzdr setup` les écrit) :"
        ));
        for path in mounts {
            text.push(format!("[[sandbox.mount]]\npath = \"{path}\"\naccess = \"ro\""));
        }
    }
    text.join("\n")
}

pub fn token(context: &Context) -> Result<(), CliError> {
    let path = serve::home().join("token");
    let token = std::fs::read_to_string(&path).map_err(|e| {
        CliError::refused(tr!(
            "no token yet: start the server once ({}: {e})",
            "pas encore de jeton : démarrez le serveur une fois ({} : {e})",
            path.display()
        ))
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
            "git": "git version 2", "harnesses": [], "mounts": [], "git_identity": null,
        })
    }

    #[test]
    fn doctor_says_macos_is_experimental_and_linux_is_not() {
        assert!(diagnosis(&document("seatbelt")).contains("experimental"));
        assert!(!diagnosis(&document("bubblewrap")).contains("experimental"));
        assert_eq!(document("seatbelt")["sandbox"]["experimental"], true);
        assert_eq!(document("bubblewrap")["sandbox"]["experimental"], false);
    }

    #[test]
    fn doctor_skips_toolchains_already_mounted_in_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".cargo/bin")).unwrap();
        std::fs::create_dir_all(dir.path().join(".rustup")).unwrap();
        let all = toolchains(Some(dir.path()));
        assert_eq!(all, vec!["~/.cargo/bin", "~/.rustup"]);
        // Filtering against configured mounts must drop ~/.cargo/bin and keep ~/.rustup.
        let unmounted = unmounted_toolchains(Some(dir.path()), &["~/.cargo/bin".to_owned()]);
        assert_eq!(unmounted, vec!["~/.rustup"]);
    }
}
