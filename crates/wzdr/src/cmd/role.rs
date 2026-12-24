//! `wzdr role …`. A role is saved whole (`PUT`): a change reads it, changes it and writes it back.

use crate::text::{pick, tr};
use clap::{Args, Subcommand};
use serde_json::{Value, json};

use super::{Context, each, encoded, field, text_or_stdin};
use crate::client::CliError;

#[derive(Subcommand)]
pub enum RoleCommand {
    /// All roles
    List,
    /// One role
    Show { name: String },
    /// Create a role, or change what is given of one
    Set(SetArgs),
    /// Let a role be launched again
    Enable { name: String },
    /// Launch a role no more
    Disable { name: String },
}

#[derive(Args)]
pub struct SetArgs {
    name: String,
    /// What the role is for; needed for a new one
    #[arg(long, value_parser = ["work", "review"])]
    duty: Option<String>,
    /// The harness that runs it; needed for a new one
    #[arg(long, value_name = "ID")]
    harness: Option<String>,
    /// An empty name leaves the choice to the harness
    #[arg(long)]
    model: Option<String>,
    /// An empty name leaves the choice to the harness
    #[arg(long)]
    effort: Option<String>,
    /// What the role is told about itself; `-` reads standard input
    #[arg(long, value_name = "TEXT")]
    prompt: Option<String>,
    /// A skill the role reads; given again, the list is replaced
    #[arg(long, value_name = "NAME")]
    skill: Vec<String>,
    /// How many of it may run at once
    #[arg(long, value_name = "N")]
    max_instances: Option<u32>,
    #[arg(long, value_parser = ["host", "none"])]
    network: Option<String>,
    #[arg(long, value_parser = ["enforced", "off"])]
    sandbox: Option<String>,
}

pub fn run(context: &Context, command: RoleCommand) -> Result<(), CliError> {
    match command {
        RoleCommand::List => {
            context.get("/api/roles", &|roles| each(roles, pick("No role.", "Aucun rôle."), line))
        }
        RoleCommand::Show { name } => {
            let roles = context.client()?.get("/api/roles")?;
            let role = find(&roles, &name).ok_or_else(|| unknown(&name))?;
            context.out.show(role, &|role| {
                let mut text = line(role);
                for name in ["model", "effort", "skills", "prompt"] {
                    if !role[name].is_null() {
                        text.push_str(&format!("\n{name}: {}", field(role, name)));
                    }
                }
                text
            });
            Ok(())
        }
        RoleCommand::Set(args) => set(context, args),
        RoleCommand::Enable { name } => activate(context, &name, true),
        RoleCommand::Disable { name } => activate(context, &name, false),
    }
}

fn find<'a>(roles: &'a Value, name: &str) -> Option<&'a Value> {
    roles.as_array()?.iter().find(|role| role["name"] == name)
}

pub(super) fn unknown(name: &str) -> CliError {
    CliError::Refused {
        status: 404,
        code: "not_found".into(),
        message: tr!("there is no role `{name}`", "il n'y a pas de rôle `{name}`"),
    }
}

fn save(context: &Context, name: &str, role: &Value) -> Result<(), CliError> {
    context.send("PUT", &format!("/api/roles/{}", encoded(name)), role, &line)
}

fn activate(context: &Context, name: &str, active: bool) -> Result<(), CliError> {
    let roles = context.client()?.get("/api/roles")?;
    let mut role = find(&roles, name).ok_or_else(|| unknown(name))?.clone();
    role["active"] = json!(active);
    save(context, name, &role)
}

fn set(context: &Context, args: SetArgs) -> Result<(), CliError> {
    let roles = context.client()?.get("/api/roles")?;
    let mut role = match find(&roles, &args.name) {
        Some(role) => role.clone(),
        None => {
            if args.duty.is_none() || args.harness.is_none() {
                return Err(CliError::Usage(tr!(
                    "there is no role `{}`: a new one needs `--duty` and `--harness`",
                    "il n'y a pas de rôle `{}` : un nouveau a besoin de `--duty` et `--harness`",
                    args.name
                )));
            }
            json!({
                "name": args.name, "model": null, "effort": null, "prompt": "", "skills": [],
                "max_instances": 1, "network": "host", "sandbox": "enforced", "active": true,
            })
        }
    };
    let words = [
        ("duty", args.duty),
        ("harness", args.harness),
        ("network", args.network),
        ("sandbox", args.sandbox),
    ];
    for (name, value) in words {
        if let Some(value) = value {
            role[name] = json!(value);
        }
    }
    for (name, value) in [("model", args.model), ("effort", args.effort)] {
        if let Some(value) = value {
            role[name] = json!(Some(value).filter(|v| !v.is_empty()));
        }
    }
    if let Some(prompt) = args.prompt {
        role["prompt"] = json!(text_or_stdin(&prompt)?);
    }
    if !args.skill.is_empty() {
        role["skills"] = json!(args.skill);
    }
    if let Some(max) = args.max_instances {
        role["max_instances"] = json!(max);
    }
    save(context, &args.name, &role)
}

pub(super) fn line(role: &Value) -> String {
    let active = if role["active"] == true { "" } else { pick(" · disabled", " · désactivé") };
    let model = role["model"]
        .as_str()
        .filter(|m| !m.is_empty())
        .map(|m| tr!(" · model {m}", " · modèle {m}"))
        .unwrap_or_default();
    tr!(
        "{} · {} on {}{model} · at most {} · network {} · sandbox {}{active}",
        "{} · {} sur {}{model} · au plus {} · réseau {} · bac à sable {}{active}",
        field(role, "name"),
        field(role, "duty"),
        field(role, "harness"),
        field(role, "max_instances"),
        field(role, "network"),
        field(role, "sandbox")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_line_shows_model_when_set_and_omits_it_when_null() {
        let without = json!({
            "name": "worker", "duty": "work", "harness": "claude-code",
            "model": null, "max_instances": 1, "network": "host",
            "sandbox": "enforced", "active": true
        });
        assert!(!line(&without).contains("model"));
        let with = json!({
            "name": "worker", "duty": "work", "harness": "claude-code",
            "model": "sonnet", "max_instances": 1, "network": "host",
            "sandbox": "enforced", "active": true
        });
        assert!(line(&with).contains("model sonnet"), "{}", line(&with));
    }
}
