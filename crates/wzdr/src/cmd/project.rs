//! `wzdr init` and `wzdr project …`.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use serde_json::{Value, json};
use wzdr_git::Repo;

use super::{Context, each, encoded, field, fields, instant, text_or_stdin};
use crate::client::CliError;

#[derive(Args)]
pub struct InitArgs {
    /// The project's name (default: the folder's)
    #[arg(long)]
    name: Option<String>,
    /// The command that checks the project before a merge
    #[arg(long, value_name = "CMD")]
    verify: Option<String>,
}

#[derive(Subcommand)]
pub enum ProjectCommand {
    /// All projects
    List,
    /// One project
    Show { slug: String },
    /// Change a project (the user)
    Set {
        slug: String,
        #[arg(long)]
        name: Option<String>,
        /// The branch the merge queue moves
        #[arg(long, value_name = "BRANCH")]
        main_branch: Option<String>,
        /// The check command; an empty one clears it
        #[arg(long, value_name = "CMD")]
        verify: Option<String>,
        /// One line, shown on the project's lane; an empty one clears it (the user or the lead)
        #[arg(long, value_name = "TEXT")]
        description: Option<String>,
        /// `scoping`, `active` or `done` (the lead may move between the first two)
        #[arg(long, value_name = "STATUS")]
        status: Option<String>,
    },
    /// Set a project apart, when none of its cards is open (the user)
    Archive { slug: String },
    /// Bring an archived project back (the user)
    Unarchive { slug: String },
    /// Say that a project builds on another (the user or the lead)
    Link { slug: String, to: String },
    /// Say that a project no longer builds on another (the user or the lead)
    Unlink { slug: String, to: String },
    /// A project's specification: read it, list its versions, save one (the user or the lead)
    Spec {
        slug: String,
        /// Read this version instead of the current one
        #[arg(long, value_name = "N", conflicts_with_all = ["history", "set", "restore"])]
        version: Option<u32>,
        /// List the versions, newest first, with no text
        #[arg(long, conflicts_with_all = ["set", "restore"])]
        history: bool,
        /// Save the text of this file (`-`: standard input) as a new version
        #[arg(long, value_name = "FILE", requires = "base", conflicts_with = "restore")]
        set: Option<String>,
        /// The version the text was written from: a stale one is refused
        #[arg(long, value_name = "N", requires = "set")]
        base: Option<u32>,
        /// What changed, one line
        #[arg(short = 'm', long = "message", value_name = "NOTE", requires = "set")]
        note: Option<String>,
        /// Save the text of version N again, on top of the current version
        #[arg(long, value_name = "N", conflicts_with = "history")]
        restore: Option<u32>,
    },
}

/// The folder of the repository around the current one: the first that holds a `.git` folder.
pub(super) fn repository() -> Option<PathBuf> {
    repository_around(&std::env::current_dir().ok()?)
}

/// The folder of the repository around `here`.
pub(super) fn repository_around(here: &Path) -> Option<PathBuf> {
    here.ancestors().find(|folder| folder.join(".git").is_dir()).map(Path::to_owned)
}

/// `main`, else `master`, else the branch the checkout is on.
fn main_branch(root: &Path) -> Result<Option<String>, CliError> {
    for name in ["main", "master"] {
        let repo = Repo::open(root, name).map_err(|e| CliError::refused(e.to_string()))?;
        if repo.main_sha().is_ok() {
            return Ok(Some(name.to_owned()));
        }
    }
    let head = std::fs::read_to_string(root.join(".git/HEAD")).unwrap_or_default();
    Ok(head.trim().strip_prefix("ref: refs/heads/").map(str::to_owned))
}

/// A name as a project's slug: lower-case letters, digits and `-`.
fn slug(name: &str) -> String {
    let name = name.to_lowercase();
    let words: Vec<&str> =
        name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { "project".to_owned() } else { words.join("-") }
}

pub fn init(context: &Context, args: &InitArgs) -> Result<(), CliError> {
    let root = repository().ok_or_else(|| {
        CliError::refused("this folder is in no git repository: run `git init` and commit first")
    })?;
    let verify = args.verify.as_deref().map(text_or_stdin).transpose()?;
    let body = register(context, &root, args.name.clone(), verify)?;
    context.out.body(&body, &line)
}

/// The repository at `root` registered as a project: the server's answer, as it came.
pub(super) fn register(
    context: &Context,
    root: &Path,
    name: Option<String>,
    verify: Option<String>,
) -> Result<String, CliError> {
    let folder = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = name.unwrap_or(folder);
    let body = json!({
        "slug": slug(&name),
        "name": name,
        "repo": root.to_string_lossy(),
        "main_branch": main_branch(root)?,
        "verify_cmd": verify,
    });
    context.client()?.send_raw("POST", "/api/projects", &body)
}

/// The project a new card goes to when none is named: the one of the agent's card, else the one of
/// the current folder, else the only one.
pub(super) fn current(context: &Context) -> Result<String, CliError> {
    let client = context.client()?;
    let projects = client.get("/api/projects")?;
    let all: Vec<&Value> = projects
        .as_array()
        .into_iter()
        .flatten()
        .filter(|project| project["archived_at"].is_null())
        .collect();
    let card = std::env::var("WZDR_CARD").ok().and_then(|id| id.parse::<i64>().ok());
    let found = match card {
        Some(id) => {
            let id = client.get(&format!("/api/cards/{id}"))?["project_id"].clone();
            all.iter().find(|project| project["id"] == id)
        }
        None => {
            let here = std::env::current_dir().unwrap_or_default();
            all.iter()
                .find(|project| here.starts_with(field(project, "repo")))
                .or_else(|| all.first().filter(|_| all.len() == 1))
        }
    };
    found.map(|project| field(project, "slug")).ok_or_else(|| {
        CliError::Usage(
            "which project? name one with `--project`, or register one with `wzdr init`".into(),
        )
    })
}

pub fn run(context: &Context, command: ProjectCommand) -> Result<(), CliError> {
    match command {
        ProjectCommand::List => {
            context.get("/api/projects", &|projects| each(projects, "No project.", line))
        }
        ProjectCommand::Show { slug } => {
            context.get(&format!("/api/projects/{}", encoded(&slug)), &|project| {
                let names = [
                    "status",
                    "description",
                    "repo",
                    "main_branch",
                    "verify_cmd",
                    "spec_version",
                    "builds_on",
                    "used_by",
                    "created_at",
                    "archived_at",
                ];
                format!("{}\n{}", line(project), fields(project, &names))
            })
        }
        ProjectCommand::Set { slug, name, main_branch, verify, description, status } => {
            let verify = verify.as_deref().map(text_or_stdin).transpose()?;
            let body = json!({
                "name": name,
                "main_branch": main_branch,
                "verify_cmd": verify,
                "description": description,
                "status": status,
            });
            context.send("PATCH", &format!("/api/projects/{}", encoded(&slug)), &body, &line)
        }
        ProjectCommand::Archive { slug } => {
            let path = format!("/api/projects/{}/archive", encoded(&slug));
            context.send("POST", &path, &json!({}), &line)
        }
        ProjectCommand::Unarchive { slug } => {
            let path = format!("/api/projects/{}/unarchive", encoded(&slug));
            context.send("POST", &path, &json!({}), &line)
        }
        ProjectCommand::Link { slug, to } => {
            let path = format!("/api/projects/{}/links/{}", encoded(&slug), encoded(&to));
            context.send("PUT", &path, &json!({}), &line)
        }
        ProjectCommand::Unlink { slug, to } => {
            let path = format!("/api/projects/{}/links/{}", encoded(&slug), encoded(&to));
            context.send("DELETE", &path, &json!({}), &line)
        }
        ProjectCommand::Spec { slug, version, history, set, base, note, restore } => {
            let path = format!("/api/projects/{}/spec", encoded(&slug));
            match (set, restore) {
                (Some(source), _) => {
                    let text = read_source(&source)?;
                    let body = json!({
                        "text": text,
                        "base_version": base.unwrap_or_default(),
                        "note": note.unwrap_or_default(),
                    });
                    context.send("PUT", &path, &body, &saved)
                }
                (None, Some(version)) => restore_version(context, &path, version),
                (None, None) if history => context.get(&format!("{path}/versions"), &|versions| {
                    each(versions, "No version yet.", version_line)
                }),
                (None, None) => read_spec(context, &path, version),
            }
        }
    }
}

pub(super) fn line(project: &Value) -> String {
    let mut line = format!(
        "{} · {} · {} · {}",
        field(project, "slug"),
        field(project, "name"),
        field(project, "status"),
        field(project, "repo")
    );
    if let Some(text) = project["description"].as_str().filter(|text| !text.is_empty()) {
        line.push_str(&format!(" · {text}"));
    }
    line
}

/// The text of the file `source` names, or all of standard input when it is `-`.
fn read_source(source: &str) -> Result<String, CliError> {
    if source == "-" {
        return text_or_stdin(source);
    }
    std::fs::read_to_string(source)
        .map_err(|e| CliError::Usage(format!("cannot read {source}: {e}")))
}

/// What a saved version says of itself.
fn saved(spec: &Value) -> String {
    format!(
        "{} · version {} · {}",
        field(spec, "project"),
        field(spec, "version"),
        field(spec, "author")
    )
}

/// One line of the history.
fn version_line(version: &Value) -> String {
    let mut line = format!(
        "{} · {} · {}",
        field(version, "version"),
        field(version, "author"),
        instant(&version["created_at"])
    );
    if let Some(note) = version["note"].as_str().filter(|note| !note.is_empty()) {
        line.push_str(&format!(" · {note}"));
    }
    line
}

/// The text on the output, and on the error output the version and how to change it: whoever reads
/// is handed the base to send back.
fn read_spec(context: &Context, path: &str, version: Option<u32>) -> Result<(), CliError> {
    let at = match version {
        Some(n) => format!("{path}/versions/{n}"),
        None => path.to_owned(),
    };
    let body = context.client()?.get_raw(&at)?;
    context.out.body(&body, &|spec| field(spec, "text"))?;
    if !context.out.json {
        let current = context.client()?.get(path)?;
        let n = field(&current, "version");
        eprintln!("version {n} — to change it: --set <file> --base {n}");
    }
    Ok(())
}

/// Version `version`'s text, saved on the current version with the note « restores version N ».
fn restore_version(context: &Context, path: &str, version: u32) -> Result<(), CliError> {
    let client = context.client()?;
    let old = client.get(&format!("{path}/versions/{version}"))?;
    let current = client.get(path)?;
    let body = json!({
        "text": old["text"],
        "base_version": current["version"],
        "note": format!("restores version {version}"),
    });
    context.send("PUT", path, &body, &saved)
}
