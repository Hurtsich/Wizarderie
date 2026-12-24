//! `wzdr init` and `wzdr project …`.

use crate::text::{pick, tr};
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
        /// `local` or `pull_request`: how validated cards reach the main branch (the user)
        #[arg(long, value_name = "MODE")]
        merge: Option<String>,
    },
    /// Set a project apart, when none of its cards is open (the user)
    Archive { slug: String },
    /// Bring an archived project back (the user)
    Unarchive { slug: String },
    /// Say that a project builds on another (the user or the lead)
    Link { slug: String, to: String },
    /// Say that a project no longer builds on another (the user or the lead)
    Unlink { slug: String, to: String },
    /// The repositories more of a project, for an app made of several services
    #[command(subcommand)]
    Repo(RepoCommand),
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

#[derive(Subcommand)]
pub enum RepoCommand {
    /// Add a repository to a project (the user): the one of the current folder, or `--path`
    Add {
        slug: String,
        #[arg(long, value_name = "PATH")]
        path: Option<String>,
        /// What a card says after `--repo` (default: the folder's name)
        #[arg(long)]
        name: Option<String>,
        /// The branch the merge queue moves (default: `main`)
        #[arg(long, value_name = "BRANCH")]
        main_branch: Option<String>,
        /// The check command run before a merge in this repository
        #[arg(long, value_name = "CMD")]
        verify: Option<String>,
    },
    /// The repositories more of a project
    List { slug: String },
    /// Change a repository's branch or check command (the user)
    Set {
        slug: String,
        name: String,
        #[arg(long, value_name = "BRANCH")]
        main_branch: Option<String>,
        /// The check command; an empty one clears it
        #[arg(long, value_name = "CMD")]
        verify: Option<String>,
    },
    /// Remove a repository, while no card names it (the user)
    Remove { slug: String, name: String },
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
        CliError::refused(tr!(
            "this folder is in no git repository: run `git init` and commit first",
            "ce dossier n'est dans aucun dépôt git : lancez `git init` et commitez d'abord"
        ))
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
/// the current folder, else the only one. The folder of an archived project is refused: it never
/// falls to another project.
pub(super) fn current(context: &Context) -> Result<String, CliError> {
    let client = context.client()?;
    let projects = client.get("/api/projects")?;
    let all: Vec<&Value> = projects.as_array().into_iter().flatten().collect();
    let active: Vec<&Value> =
        all.iter().copied().filter(|project| project["archived_at"].is_null()).collect();
    let card = std::env::var("WZDR_CARD").ok().and_then(|id| id.parse::<i64>().ok());
    let found = match card {
        Some(id) => {
            let id = client.get(&format!("/api/cards/{id}"))?["project_id"].clone();
            active.iter().find(|project| project["id"] == id).map(|project| field(project, "slug"))
        }
        None => {
            let here = std::env::current_dir().unwrap_or_default();
            match holding(&client, &all, &here)? {
                Some(project) if !project["archived_at"].is_null() => {
                    let slug = field(project, "slug");
                    return Err(CliError::refused(tr!(
                        "this folder is the repository of project `{slug}`, which is archived: bring \
                         it back with `wzdr project unarchive {slug}`, or name a project with --project",
                        "ce dossier est le dépôt du projet `{slug}`, qui est archivé : ramenez-le avec \
                         `wzdr project unarchive {slug}`, ou nommez un projet avec --project"
                    )));
                }
                Some(project) => Some(field(project, "slug")),
                None => active.first().filter(|_| active.len() == 1).map(|p| field(p, "slug")),
            }
        }
    };
    found.ok_or_else(|| {
        CliError::Usage(tr!(
            "which project? name one with `--project`, or register one with `wzdr init`",
            "quel projet ? nommez-en un avec `--project`, ou enregistrez-en un avec `wzdr init`"
        ))
    })
}

/// The project a repository of which — its own or one more — holds `here`: the innermost one, as a
/// repository may sit inside another's folder (one request a project).
fn holding<'a>(
    client: &crate::client::Client,
    projects: &[&'a Value],
    here: &Path,
) -> Result<Option<&'a Value>, CliError> {
    let mut held: Option<(usize, &Value)> = None;
    for &project in projects {
        let slug = field(project, "slug");
        let repos = client.get(&format!("/api/projects/{}/repos", encoded(&slug)))?;
        let more = repos.as_array().into_iter().flatten().map(|repo| field(repo, "path"));
        for path in std::iter::once(field(project, "repo")).chain(more) {
            if here.starts_with(&path) && held.is_none_or(|(length, _)| path.len() > length) {
                held = Some((path.len(), project));
            }
        }
    }
    Ok(held.map(|(_, project)| project))
}

/// The repository more of project `slug` that holds the current folder, if there is one: the one
/// whose path is the longest, as a repository may sit inside another's folder.
pub(super) fn repo_here(context: &Context, slug: &str) -> Result<Option<String>, CliError> {
    let here = std::env::current_dir().unwrap_or_default();
    let repos = context.client()?.get(&format!("/api/projects/{}/repos", encoded(slug)))?;
    let mut held: Vec<&Value> = repos
        .as_array()
        .into_iter()
        .flatten()
        .filter(|repo| here.starts_with(field(repo, "path")))
        .collect();
    held.sort_by_key(|repo| std::cmp::Reverse(field(repo, "path").len()));
    Ok(held.first().map(|repo| field(repo, "name")))
}

pub fn run(context: &Context, command: ProjectCommand) -> Result<(), CliError> {
    match command {
        ProjectCommand::List => context.get("/api/projects", &|projects| {
            each(projects, pick("No project.", "Aucun projet."), line)
        }),
        ProjectCommand::Show { slug } => {
            let client = context.client()?;
            let raw = client.get_raw(&format!("/api/projects/{}", encoded(&slug)))?;
            let more = client.get(&format!("/api/projects/{}/repos", encoded(&slug)))?;
            context.out.body(&raw, &|project| {
                let names = [
                    "status",
                    "description",
                    "repo",
                    "main_branch",
                    "verify_cmd",
                    "merge_mode",
                    "spec_version",
                    "builds_on",
                    "used_by",
                    "created_at",
                    "archived_at",
                ];
                let mut shown = project.clone();
                if !checked(project) {
                    shown["verify_cmd"] = json!(unchecked());
                }
                let mut text = format!("{}\n{}", line(project), fields(&shown, &names));
                for repo in more.as_array().into_iter().flatten() {
                    text.push_str(&tr!("\nrepository: {}", "\ndépôt : {}", repo_line(repo)));
                }
                text
            })
        }
        ProjectCommand::Set { slug, name, main_branch, verify, description, status, merge } => {
            let verify = verify.as_deref().map(text_or_stdin).transpose()?;
            let body = json!({
                "name": name,
                "main_branch": main_branch,
                "verify_cmd": verify,
                "description": description,
                "status": status,
                "merge_mode": merge,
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
        ProjectCommand::Repo(command) => repos(context, command),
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
                    each(
                        versions,
                        pick("No version yet.", "Aucune version pour l'instant."),
                        version_line,
                    )
                }),
                (None, None) => read_spec(context, &path, version),
            }
        }
    }
}

fn repos(context: &Context, command: RepoCommand) -> Result<(), CliError> {
    match command {
        RepoCommand::Add { slug, path, name, main_branch, verify } => {
            // The server resolves the path; here it is only found.
            let path = match path {
                Some(path) => path,
                None => repository()
                    .ok_or_else(|| {
                        CliError::refused(tr!(
                            "this folder is in no git repository: go into one, or give `--path`",
                            "ce dossier n'est dans aucun dépôt git : allez dans l'un d'eux, ou donnez `--path`"
                        ))
                    })?
                    .to_string_lossy()
                    .into_owned(),
            };
            let verify = verify.as_deref().map(text_or_stdin).transpose()?;
            let body = json!({
                "path": path,
                "name": name,
                "main_branch": main_branch,
                "verify_cmd": verify,
            });
            let route = format!("/api/projects/{}/repos", encoded(&slug));
            context.send("POST", &route, &body, &repo_line)
        }
        RepoCommand::List { slug } => {
            let route = format!("/api/projects/{}/repos", encoded(&slug));
            context.get(&route, &|repos| {
                each(repos, pick("No repository more.", "Aucun dépôt supplémentaire."), repo_line)
            })
        }
        RepoCommand::Set { slug, name, main_branch, verify } => {
            let verify = verify.as_deref().map(text_or_stdin).transpose()?;
            let body = json!({"main_branch": main_branch, "verify_cmd": verify});
            let route = format!("/api/projects/{}/repos/{}", encoded(&slug), encoded(&name));
            context.send("PATCH", &route, &body, &repo_line)
        }
        RepoCommand::Remove { slug, name } => {
            let route = format!("/api/projects/{}/repos/{}", encoded(&slug), encoded(&name));
            context.send("DELETE", &route, &json!({}), &|left| {
                each(
                    left,
                    pick("No repository more is left.", "Il ne reste aucun dépôt supplémentaire."),
                    repo_line,
                )
            })
        }
    }
}

fn checked(project: &Value) -> bool {
    project["verify_cmd"].as_str().is_some_and(|command| !command.is_empty())
}

/// What is read where a project or a repository has no check command.
fn unchecked() -> &'static str {
    pick(
        "none: cards are merged with no verification",
        "aucune : les cartes sont fusionnées sans vérification",
    )
}

/// One repository more: its name, its path, its branch and its check command.
fn repo_line(repo: &Value) -> String {
    let mut line = format!(
        "{} · {} · {}",
        field(repo, "name"),
        field(repo, "path"),
        field(repo, "main_branch")
    );
    let command = repo["verify_cmd"].as_str().filter(|c| !c.is_empty());
    let command = command.map_or_else(|| unchecked().to_owned(), str::to_owned);
    line.push_str(&tr!(" · check: {command}", " · vérification : {command}"));
    line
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
    std::fs::read_to_string(source).map_err(|e| {
        CliError::Usage(tr!("cannot read {source}: {e}", "impossible de lire {source} : {e}"))
    })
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
        let said = tr!(
            "version {n} — to change it: --set <file> --base {n}",
            "version {n} — pour la changer : --set <fichier> --base {n}"
        );
        eprintln!("{said}");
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
