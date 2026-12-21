//! `wzdr skills`: what the sessions of the tool are told to read (plan I3 §12.4) — the proof of the
//! installation's last word, and the answer to « what does this agent know ».

use crate::text::{pick, tr};
use clap::Args;
use serde_json::{Value, json};
use wzdr_core::model::Role;
use wzdr_engine::SkillRef;
use wzdr_engine::skills::{self, SkillInfo};

use super::{Context, field, role};
use crate::client::CliError;
use crate::serve;

#[derive(Args)]
pub struct SkillsArgs {
    /// The section of the first message a run of this role reads under « Skills » (asks the server
    /// for the role)
    #[arg(long, value_name = "NAME")]
    role: Option<String>,
}

fn line(skill: &SkillInfo) -> String {
    let mut line = tr!(
        "{} · {} · {} · {} bytes",
        "{} · {} · {} · {} octets",
        skill.name,
        skill.duty,
        skill.read,
        skill.bytes
    );
    if skill.edited {
        line.push_str(pick(" · edited", " · modifiée"));
    }
    if skill.newer {
        line.push_str(pick(" · newer text beside it", " · texte plus récent à côté"));
    }
    line
}

fn listing(infos: &[SkillInfo]) -> String {
    let mut lines: Vec<String> = infos.iter().map(line).collect();
    if lines.is_empty() {
        lines.push(tr!(
            "No skill is installed: the server installs them at its start.",
            "Aucune compétence n'est installée : le serveur les installe à son démarrage."
        ));
    }
    lines.extend(skills::oversize(infos));
    lines.join("\n")
}

pub fn run(context: &Context, args: &SkillsArgs) -> Result<(), CliError> {
    let home = serve::home();
    let Some(name) = &args.role else {
        let infos = skills::listing(&home).map_err(serve::failed)?;
        context.out.show(&json!(infos), &|_| listing(&infos));
        return Ok(());
    };
    let roles = context.client()?.get("/api/roles")?;
    let found = roles.as_array().into_iter().flatten().find(|role| field(role, "name") == *name);
    let found = found.ok_or_else(|| role::unknown(name))?;
    let role: Role = serde_json::from_value(found.clone()).map_err(|e| {
        CliError::Unreachable(tr!(
            "the server's role is unreadable: {e}",
            "le rôle du serveur est illisible : {e}"
        ))
    })?;
    let infos = skills::for_role(&home, &role).map_err(serve::failed)?;
    let refs: Vec<SkillRef> = infos
        .iter()
        .map(|info| SkillRef {
            name: info.name.clone(),
            path: home.join("skills").join(&info.name).join("SKILL.md").display().to_string(),
            read: info.read.clone(),
        })
        .collect();
    let section = wzdr_engine::skills_section(&refs);
    let document: Value = json!({"role": name, "skills": infos, "section": section});
    context.out.show(&document, &|document| field(document, "section"));
    Ok(())
}
