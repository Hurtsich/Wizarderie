//! The forge's program and the pull requests the board waits for (plan of I4, §11).
//!
//! Two of its commands only, `pr create` and `pr view --json`, with the user's own environment and
//! login: the tool holds no credential of a forge.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use wzdr_core::changes::Landed;
use wzdr_core::config::Config;
use wzdr_core::model::{Card, CardId, RunKind};
use wzdr_core::snapshot::PullRequestReason;
use wzdr_git::FfOutcome;

use crate::ctx::{Ctx, lock};
use crate::merge;

/// The oldest version of the program whose two commands were measured.
pub const MIN_VERSION: &str = "2.45.0";
/// Between two reads of an open pull request, and between two tries of one that did not open.
pub const PR_POLL_SECS: u64 = 300;
/// What a push or a fetch is given.
pub const FORGE_GIT_SECS: u64 = wzdr_git::REMOTE_SECS;
/// The remote a pull request is pushed to and opened on.
pub(crate) const REMOTE: &str = "origin";
const PROGRAM: &str = "gh";
/// What the program is given: left alone it gives up after thirty seconds.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the program found, or not found, is believed.
const PROGRAM_FOR: Duration = Duration::from_secs(60);
/// Reads without an answer before the card says so.
const SILENT_READS: u32 = 3;

/// What the forge says of a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullState {
    Open { conflicts: bool },
    Merged { sha: String, base: String, files: Vec<String> },
    Closed,
}

/// The forge's program: the one the configuration names, else `gh` on the `PATH`. An error when
/// there is none, or one older than [`MIN_VERSION`].
pub fn program(config: &Config, path: &[PathBuf]) -> Result<PathBuf, String> {
    let program = match &config.forge.program {
        Some(named) => PathBuf::from(named),
        None => path.iter().map(|dir| dir.join(PROGRAM)).find(|found| found.is_file()).ok_or_else(
            || {
                format!(
                    "there is no `{PROGRAM}` on the PATH: install it, or name it in `[forge]` of \
                     config.toml"
                )
            },
        )?,
    };
    let said = run(&program, &["--version"], None)?;
    let version = said.stdout.split_whitespace().nth(2).and_then(numbers);
    let (Some(version), Some(oldest)) = (version, numbers(MIN_VERSION)) else {
        return Err(format!("{} does not say its version", program.display()));
    };
    if version < oldest {
        return Err(format!(
            "{} is older than {MIN_VERSION}: update it to merge by pull request",
            program.display()
        ));
    }
    Ok(program)
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// Opens the pull request of the branch `head` onto `base` and gives its address; the address of
/// the one that is already open for that branch.
pub fn open(
    program: &Path,
    remote: &str,
    base: &str,
    head: &str,
    title: &str,
    body: &str,
) -> Result<String, String> {
    let args = [
        "pr",
        "create",
        "--repo",
        remote,
        "--base",
        base,
        "--head",
        head,
        "--title",
        title,
        "--body-file",
        "-",
    ];
    let said = run(program, &args, Some(body))?;
    if said.code == Some(0) {
        return address(said.stdout.lines()).ok_or_else(|| not_understood(&said.stdout));
    }
    let mut lines = said.stderr.lines().skip_while(|line| !line.ends_with("already exists:"));
    match lines.next().and_then(|_| address(lines)) {
        Some(url) => Ok(url),
        None => Err(first_line(&said.stderr)),
    }
}

fn address<'a>(mut lines: impl Iterator<Item = &'a str>) -> Option<String> {
    let line = lines.next()?.trim();
    (line.starts_with("https://") || line.starts_with("http://")).then(|| line.to_owned())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    state: String,
    base_ref_name: String,
    merge_commit: Option<Commit>,
    mergeable: String,
    files: Vec<ChangedFile>,
}

#[derive(Deserialize)]
struct Commit {
    oid: String,
}

#[derive(Deserialize)]
struct ChangedFile {
    path: String,
}

/// The state of the pull request at `url`. An answer of another shape is an error, never a guess.
pub fn state(program: &Path, url: &str) -> Result<PullState, String> {
    let fields = "state,baseRefName,mergeCommit,mergeable,files";
    let said = run(program, &["pr", "view", url, "--json", fields], None)?;
    if said.code != Some(0) {
        return Err(first_line(&said.stderr));
    }
    let view: View =
        serde_json::from_str(&said.stdout).map_err(|_| not_understood(&said.stdout))?;
    match (view.state.as_str(), view.merge_commit) {
        // `UNKNOWN` is « not worked out yet ».
        ("OPEN", _) => Ok(PullState::Open { conflicts: view.mergeable == "CONFLICTING" }),
        ("CLOSED", _) => Ok(PullState::Closed),
        ("MERGED", Some(commit)) => Ok(PullState::Merged {
            sha: commit.oid,
            base: view.base_ref_name,
            files: view.files.into_iter().map(|file| file.path).collect(),
        }),
        _ => Err(not_understood(&said.stdout)),
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().find(|line| !line.trim().is_empty());
    line.unwrap_or("the forge's program failed and said nothing").trim().to_owned()
}

fn not_understood(said: &str) -> String {
    format!("the forge's program answered what is not understood: {}", first_line(said))
}

/// The address of a remote without the user and token an `https` one may carry.
pub(crate) fn without_user(address: &str) -> String {
    for scheme in ["https://", "http://"] {
        if let Some(rest) = address.strip_prefix(scheme) {
            let host = rest.split('/').next().unwrap_or(rest);
            let cut = host.rfind('@').map_or(0, |at| at + 1);
            return format!("{scheme}{}", &rest[cut..]);
        }
    }
    address.to_owned()
}

struct Said {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Runs the program from `/`, so that no folder's remotes choose the project, and stops its whole
/// group after [`PATIENCE`].
fn run(program: &Path, args: &[&str], input: Option<&str>) -> Result<Said, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", program.display());
    let mut child = Command::new(program)
        .args(args)
        .current_dir("/")
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(failed)?;
    // From threads: a description fills a pipe, and so may an answer.
    if let Some((mut pipe, text)) = child.stdin.take().zip(input.map(str::to_owned)) {
        thread::spawn(move || {
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + PATIENCE;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if Instant::now() >= deadline {
            let group = format!("-{}", child.id());
            let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
            child.wait().map_err(failed)?;
            return Err(format!("no answer from the forge's program in {} s", PATIENCE.as_secs()));
        }
        thread::sleep(Duration::from_millis(20));
    };
    let joined = |reader: thread::JoinHandle<String>| reader.join().unwrap_or_default();
    Ok(Said { code: status.code(), stdout: joined(stdout), stderr: joined(stderr) })
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// What the engine remembers of the forge between two ticks. Nothing of it is stored.
pub(crate) struct Forge {
    pub poll_ms: AtomicU64,
    reading: AtomicBool,
    read_at: Mutex<Option<Instant>>,
    program: Mutex<Option<(Instant, Result<PathBuf, String>)>>,
    /// The cards whose pull request did not open: when, and what was in the way.
    held: Mutex<BTreeMap<CardId, (Instant, String)>>,
    /// What the last read found in the way of a waiting card.
    details: Mutex<BTreeMap<CardId, PullRequestReason>>,
    /// Reads in a row without an answer.
    silent: Mutex<BTreeMap<CardId, u32>>,
}

impl Default for Forge {
    fn default() -> Forge {
        Forge {
            poll_ms: AtomicU64::new(PR_POLL_SECS * 1_000),
            reading: AtomicBool::new(false),
            read_at: Mutex::default(),
            program: Mutex::default(),
            held: Mutex::default(),
            details: Mutex::default(),
            silent: Mutex::default(),
        }
    }
}

impl Forge {
    fn period(&self) -> Duration {
        Duration::from_millis(self.poll_ms.load(Ordering::Relaxed))
    }

    pub fn program(&self, config: &Config, path: &[PathBuf]) -> Result<PathBuf, String> {
        let mut held = lock(&self.program);
        if let Some((at, found)) = held.as_ref()
            && at.elapsed() < PROGRAM_FOR.min(self.period())
        {
            return found.clone();
        }
        let found = program(config, path);
        *held = Some((Instant::now(), found.clone()));
        found
    }

    /// The card is tried again after one period.
    pub fn hold(&self, card: CardId, detail: &str) {
        lock(&self.held).insert(card, (Instant::now(), detail.to_owned()));
    }

    pub fn holding(&self, card: CardId) -> Option<String> {
        let held = lock(&self.held);
        let (at, detail) = held.get(&card)?;
        (at.elapsed() < self.period()).then(|| detail.clone())
    }

    pub fn detail(&self, card: CardId) -> Option<PullRequestReason> {
        lock(&self.details).get(&card).cloned()
    }

    /// Whether a round of reads is to start; the caller that is told so runs [`round`].
    pub fn due(&self) -> bool {
        let mut at = lock(&self.read_at);
        if at.is_some_and(|at| at.elapsed() < self.period())
            || self.reading.swap(true, Ordering::SeqCst)
        {
            return false;
        }
        *at = Some(Instant::now());
        true
    }
}

/// One read of each waiting pull request. It stops at the first that is not answered, so that a
/// forge that is away costs one patience and not one a card.
pub(crate) fn round(ctx: &Ctx) {
    if read_all(ctx) {
        ctx.poke();
    }
    ctx.forge.reading.store(false, Ordering::SeqCst);
}

/// Returns whether something a card says changed.
fn read_all(ctx: &Ctx) -> bool {
    let mut cards = match ctx.store.cards_awaiting_pull_request() {
        Ok(cards) => cards,
        Err(error) => {
            tracing::warn!("the pull requests are not read: {error}");
            return false;
        }
    };
    let waiting: Vec<CardId> = cards.iter().map(|card| card.id).collect();
    lock(&ctx.forge.details).retain(|card, _| waiting.contains(card));
    lock(&ctx.forge.silent).retain(|card, _| waiting.contains(card));
    if cards.is_empty() {
        return false;
    }
    let before = lock(&ctx.forge.details).clone();
    let program = match ctx.forge.program(&ctx.config, &ctx.host.path) {
        Ok(program) => program,
        Err(error) => {
            for card in waiting {
                lock(&ctx.forge.details)
                    .insert(card, PullRequestReason::ForgeUnavailable { detail: error.clone() });
            }
            return before != *lock(&ctx.forge.details);
        }
    };
    // The ones that did not answer last time go last: one bad address does not hide the others.
    let silent = lock(&ctx.forge.silent).clone();
    cards.sort_by_key(|card| (silent.get(&card.id).copied().unwrap_or(0), card.id));
    let mut landed = false;
    for card in cards {
        let Some(url) = card.pull_request.clone() else { continue };
        let detail = match state(&program, &url) {
            Ok(said) => {
                lock(&ctx.forge.silent).remove(&card.id);
                // An open pull request changes nothing on the board but, at times, its detail.
                let ends = !matches!(said, PullState::Open { .. });
                let detail = follow(ctx, &card, said);
                landed |= ends && detail.is_none();
                detail
            }
            Err(error) => {
                let mut silent = lock(&ctx.forge.silent);
                let reads = silent.entry(card.id).or_default();
                *reads += 1;
                if *reads >= SILENT_READS {
                    lock(&ctx.forge.details)
                        .insert(card.id, PullRequestReason::ForgeUnreachable { detail: error });
                }
                break;
            }
        };
        match detail {
            Some(detail) => lock(&ctx.forge.details).insert(card.id, detail),
            None => lock(&ctx.forge.details).remove(&card.id),
        };
    }
    landed || before != *lock(&ctx.forge.details)
}

/// Does what the forge's answer asks. Returns what is in the way, if something is.
fn follow(ctx: &Ctx, card: &Card, said: PullState) -> Option<PullRequestReason> {
    let (sha, base, files) = match said {
        PullState::Open { conflicts } => {
            return conflicts.then_some(PullRequestReason::Conflict);
        }
        PullState::Closed => {
            if let Err(error) = ctx.store.close_pull_request(card.id, ctx.now()) {
                return Some(PullRequestReason::Other { detail: error.to_string() });
            }
            return None;
        }
        PullState::Merged { sha, base, files } => (sha, base, files),
    };
    let opened = ctx.project_of(card).and_then(|project| ctx.repo(&project));
    let repo = match opened {
        Ok(repo) => repo,
        Err(error) => return Some(PullRequestReason::Other { detail: error.to_string() }),
    };
    match repo.follow_remote_main(REMOTE) {
        Ok(FfOutcome::Advanced { .. }) => {}
        Ok(FfOutcome::MainDirty { files }) => {
            return Some(PullRequestReason::MainDirty { files });
        }
        Ok(FfOutcome::MainMoved) => {
            return Some(PullRequestReason::MainMoved { remote: REMOTE.to_owned() });
        }
        Err(error) => {
            return Some(PullRequestReason::MainCannotFollow {
                detail: first_line(&error.to_string()),
            });
        }
    }
    match repo.main_holds(&sha) {
        Ok(true) => {}
        Ok(false) => {
            return Some(PullRequestReason::CommitMissing { base });
        }
        Err(error) => return Some(PullRequestReason::Other { detail: error.to_string() }),
    }
    // The card may have been reopened while the forge was asked.
    let still = ctx.store.card(card.id).is_ok_and(|now| now.pull_request == card.pull_request);
    if !still {
        return None;
    }
    // Read while the card's branch is still there: how a forge lands a branch is known from it.
    let from = repo.tip(card.id).and_then(|tip| match tip {
        Some(tip) => repo.landed_from(&tip, &sha).map(Some),
        None => Ok(None),
    });
    let from = from.unwrap_or_else(|error| {
        tracing::warn!(card = card.id, "where the merge started is not recorded: {error}");
        None
    });
    let landed = Landed { base: from, sha };
    let run = ctx
        .store
        .runs(Some(card.id), false)
        .map(|runs| runs.into_iter().find(|run| run.kind == RunKind::Merge));
    let marked = match run {
        Ok(Some(run)) => ctx.store.mark_landed(run.id, card.id, &landed, &files, ctx.now()),
        Ok(None) => return Some(PullRequestReason::NoMergeRun),
        Err(error) => return Some(PullRequestReason::Other { detail: error.to_string() }),
    };
    if let Err(error) = marked {
        return Some(PullRequestReason::Other { detail: error.to_string() });
    }
    // Today's clean-up, under its own lock.
    if let Err(error) = merge::finish_interrupted(ctx) {
        tracing::warn!(card = card.id, "the clean-up is left for later: {error}");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::without_user;

    #[test]
    fn a_token_in_the_address_is_not_passed_on() {
        let clean = "https://forge.invalid/o/r";
        assert_eq!(without_user("https://me:token@forge.invalid/o/r"), clean);
        assert_eq!(without_user(clean), clean);
        assert_eq!(without_user("git@forge.invalid:o/r"), "git@forge.invalid:o/r");
        assert_eq!(without_user("https://forge.invalid/o/a@b"), "https://forge.invalid/o/a@b");
    }
}
