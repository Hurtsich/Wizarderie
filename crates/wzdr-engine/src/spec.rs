//! What an agent sees, as data (plan §12.2): the one place where a run's sandbox is described.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use wzdr_core::error::Error;
use wzdr_core::model::{Card, Project, RunId};
use wzdr_git::GitMounts;
use wzdr_sandbox::{Access, Mount, SandboxNeeds, SandboxSpec, system_mounts};

use crate::ctx::{Ctx, create_dir};

/// The empty home of an agent.
pub(crate) const GUEST_HOME: &str = "/home/agent";
/// Where the board's command line is, in the sandbox.
const GUEST_BIN: &str = "/opt/wzdr/bin";
const SYSTEM_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

pub struct SpecInput<'a> {
    pub project: &'a Project,
    pub card: &'a Card,
    pub run: RunId,
    /// Read-write: the agent's worktree, a review's own, the merge's own.
    pub workdir: &'a Path,
    pub git: &'a GitMounts,
    pub network: bool,
    pub needs: Option<&'a SandboxNeeds>,
    pub env: &'a [(String, String)],
}

/// The specification of a run's sandbox. Makes the run's folders it names.
pub fn sandbox_spec(ctx: &Ctx, input: &SpecInput) -> Result<SandboxSpec, Error> {
    let repo = ctx.repo(input.project)?;
    let run_dir = ctx.run_dir(input.run);
    let (context, tmp) = (run_dir.join("context"), run_dir.join("tmp"));
    let deliverables = ctx.project_dir(&input.project.slug).join("deliverables");
    for dir in [&context, &tmp, &deliverables] {
        create_dir(dir)?;
    }
    let work = ctx.work_dir(input.project, input.card)?;

    let mut mounts = Vec::new();
    for path in &input.git.read_only {
        mounts.push(at(path, path, Access::ReadOnly));
    }
    mounts.extend(own_alternates(ctx, repo.root(), input.card.id, &run_dir)?);
    mounts.push(at(&context, &context, Access::ReadOnly));
    mounts.push(at(&deliverables, &deliverables, Access::ReadOnly));
    mounts.push(at(&ctx.host.self_exe, &Path::new(GUEST_BIN).join("wzdr"), Access::ReadOnly));
    mounts.push(at(input.workdir, input.workdir, Access::ReadWrite));
    for path in &input.git.read_write {
        mounts.push(at(path, path, Access::ReadWrite));
    }
    mounts.push(at(&work, &work, Access::ReadWrite));
    if let Some(needs) = input.needs {
        mounts.extend(needs.mounts.iter().cloned());
    }
    mounts.extend(configured(ctx)?);

    let mut env = base_env();
    for (name, value) in &ctx.config.sandbox.env {
        upsert(&mut env, name, &expand(ctx, value));
    }
    let needed = input.needs.map(|needs| needs.env.as_slice()).unwrap_or_default();
    let git = input.git.env.as_slice();
    for (name, value) in needed.iter().chain(git).chain(input.env) {
        upsert(&mut env, name, value);
    }
    // The command line of the board comes first, whatever `PATH` was asked for.
    prefix_path(&mut env, GUEST_BIN);

    Ok(SandboxSpec {
        mounts: ordered(mounts),
        masks: env_files(repo.root())?,
        tmp,
        home: PathBuf::from(GUEST_HOME),
        env,
        network: input.network,
        chdir: input.workdir.to_owned(),
    })
}

fn at(host: &Path, guest: &Path, access: Access) -> Mount {
    Mount { host: host.to_owned(), guest: guest.to_owned(), access }
}

/// The system first, then parents before their children; one mount per guest path, the writable one.
fn ordered(mounts: Vec<Mount>) -> Vec<Mount> {
    let mut all = system_mounts();
    let system = all.len();
    for mount in mounts {
        match all.iter().position(|held| held.guest == mount.guest) {
            Some(index) if index >= system && mount.access == Access::ReadWrite => {
                all[index] = mount;
            }
            Some(_) => {}
            None => all.push(mount),
        }
    }
    all[system..].sort_by_key(|mount| mount.guest.components().count());
    all
}

fn base_env() -> Vec<(String, String)> {
    let lang = std::env::var("LANG").unwrap_or_else(|_| "C.UTF-8".to_owned());
    [("PATH", SYSTEM_PATH), ("HOME", GUEST_HOME), ("LANG", &lang), ("TERM", "dumb")]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

pub(crate) fn upsert(env: &mut Vec<(String, String)>, name: &str, value: &str) {
    match env.iter_mut().find(|(held, _)| held == name) {
        Some((_, held)) => value.clone_into(held),
        None => env.push((name.to_owned(), value.to_owned())),
    }
}

pub(crate) fn prefix_path(env: &mut Vec<(String, String)>, folder: &str) {
    let path = env.iter().find(|(name, _)| name == "PATH").map(|(_, value)| value.clone());
    let path = match path {
        Some(path) => format!("{folder}:{path}"),
        None => folder.to_owned(),
    };
    upsert(env, "PATH", &path);
}

/// `{home}` is the tool's home; `~`, at the start, the user's.
fn expand(ctx: &Ctx, text: &str) -> String {
    let text = text.replace("{home}", &ctx.home.to_string_lossy());
    match (text.strip_prefix('~'), std::env::var("HOME")) {
        (Some(rest), Ok(user)) if rest.is_empty() || rest.starts_with('/') => {
            format!("{user}{rest}")
        }
        _ => text,
    }
}

/// The mounts the configuration adds. A cache under the tool's home is made at its first use.
fn configured(ctx: &Ctx) -> Result<Vec<Mount>, Error> {
    let mut mounts = Vec::new();
    for entry in &ctx.config.sandbox.mount {
        let path = PathBuf::from(expand(ctx, &entry.path));
        if path.starts_with(ctx.home.join("cache")) {
            create_dir(&path)?;
        }
        let access = if entry.access == "rw" { Access::ReadWrite } else { Access::ReadOnly };
        mounts.push(at(&path, &path, access));
    }
    Ok(mounts)
}

/// The repository's alternates file names the stores of every live card, and the sandbox shows one:
/// git inside would complain of the others at each command. Shown instead, the folder `objects/info`
/// of this run, whose file keeps this card's line. A folder, because the host replaces the file by a
/// rename, which would take a mount put on the file itself away.
fn own_alternates(
    ctx: &Ctx,
    root: &Path,
    card: i64,
    run_dir: &Path,
) -> Result<Option<Mount>, Error> {
    let info = root.join(".git").join("objects").join("info");
    let file = info.join("alternates");
    let content = match fs::read(&file) {
        Ok(content) => content,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Internal(format!("cannot read {}: {e}", file.display()))),
    };
    let (stores, own) = (ctx.objects_root(), ctx.objects_root().join(format!("card-{card}")));
    let kept: Vec<u8> = content
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .filter(|line| {
            let path = Path::new(std::ffi::OsStr::from_bytes(line));
            path.parent() != Some(stores.as_path()) || path == own
        })
        .flat_map(|line| [line, b"\n"].concat())
        .collect();
    let shown = run_dir.join("git-info");
    create_dir(&shown)?;
    fs::write(shown.join("alternates"), kept)
        .map_err(|e| Error::Internal(format!("cannot write {}: {e}", shown.display())))?;
    Ok(Some(at(&shown, &info, Access::ReadOnly)))
}

/// The `.env*` files at the repository's root, to be shown empty. A link is masked where it leads,
/// when that is in the repository: elsewhere it shows nothing already.
fn env_files(root: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = fs::read_dir(root)
        .map_err(|e| Error::Internal(format!("cannot read {}: {e}", root.display())))?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".env"))
        .filter_map(|entry| fs::canonicalize(entry.path()).ok())
        .filter(|path| path.starts_with(root) && path.is_file())
        .collect();
    files.sort();
    files.dedup();
    Ok(files)
}
