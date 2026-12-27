//! A run from claim to end (plan §10.2, §10.3): one supervisor for every harness, which asks the
//! adapter how to start it and how to read it, and the board whether it is done.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, PipeReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::time::Duration;

use serde_json::json;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until};
use wzdr_core::error::Error;
use wzdr_core::model::{Card, EndCause, EventId, Project, Role, RunKind, Status, Timestamp, Usage};
use wzdr_core::ops::QuotaSource;
use wzdr_core::ports::Delivery;
use wzdr_core::transcript::{Places, doing};
use wzdr_git::{GitMounts, Repo};
use wzdr_harness::{
    ExitInfo, Harness, ParseState, RoleSpec, RunContext, SessionEnd, SessionEvent, Steer, steer,
};
use wzdr_sandbox::{Access, Mount, SandboxSpec, wrap};
use wzdr_store::{CardFilter, Claimed, RunEnding};

use crate::ctx::{Ctx, create_dir, lock};
use crate::prompt::{ContextFile, SkillRef, first_message};
use crate::spec::{SpecInput, prefix_path, sandbox_spec, upsert};
use crate::transcript::places;
use crate::{NUDGES, STOP_GRACE_MS, skills};

/// What a session that ended its turn without handing over is told, once.
pub(crate) const NUDGE: &str = "You ended your turn without handing over: move the card to review, \
                                give your verdict, ask a request, or say what stops you.";
/// How long the output of a process that is gone is still read.
const DRAIN: Duration = Duration::from_secs(2);
const STOP_GRACE: Duration = Duration::from_millis(STOP_GRACE_MS);

// ---- processes ---------------------------------------------------------------------------------

/// What the writer and a sender who stops waiting share: whoever claims the message first decides
/// whether it is written.
struct Ack {
    claimed: Arc<AtomicBool>,
    written: std_mpsc::SyncSender<bool>,
}

type Queue = (Vec<u8>, Option<Ack>);

/// A message handed to the writer, whose sender waits to hear of it.
pub(crate) struct Sent {
    claimed: Arc<AtomicBool>,
    written: std_mpsc::Receiver<bool>,
}

impl Sent {
    /// What became of the message after at most `wait`. The answer stays true afterwards: a message
    /// not yet begun is taken back, and one whose write is begun is queued, never « not delivered ».
    pub(crate) fn wait(self, wait: Duration) -> Delivery {
        match self.written.recv_timeout(wait) {
            Ok(true) => Delivery::Written,
            // The writer has it already: it cannot be taken back.
            Err(std_mpsc::RecvTimeoutError::Timeout)
                if self.claimed.swap(true, Ordering::SeqCst) =>
            {
                Delivery::Queued
            }
            _ => Delivery::None,
        }
    }
}

/// A session's input. A thread writes it, so that a harness that does not read blocks no one.
pub(crate) struct Stdin(std_mpsc::Sender<Queue>);

impl Stdin {
    fn new(mut pipe: ChildStdin) -> Stdin {
        let (sender, receiver) = std_mpsc::channel::<Queue>();
        std::thread::spawn(move || {
            for (bytes, ack) in receiver {
                // Taken back by its sender: never written.
                if ack.as_ref().is_some_and(|ack| ack.claimed.swap(true, Ordering::SeqCst)) {
                    continue;
                }
                let written = pipe.write_all(&bytes).and_then(|()| pipe.flush()).is_ok();
                if let Some(ack) = ack {
                    // Nobody may be waiting any more.
                    let _ = ack.written.send(written);
                }
            }
        });
        Stdin(sender)
    }

    fn send(&self, bytes: Vec<u8>) {
        // A writer that is gone is a process that is gone: its end says so.
        let _ = self.0.send((bytes, None));
    }

    /// As `send`, for a sender who says what became of the bytes.
    pub(crate) fn send_acked(&self, bytes: Vec<u8>) -> Sent {
        let (sender, written) = std_mpsc::sync_channel(1);
        let claimed = Arc::new(AtomicBool::new(false));
        let ack = Ack { claimed: Arc::clone(&claimed), written: sender };
        let _ = self.0.send((bytes, Some(ack)));
        Sent { claimed, written }
    }
}

/// A child process, leader of a process group of its own.
struct Process {
    pid: i32,
    start: Option<String>,
    output: mpsc::UnboundedReceiver<Vec<u8>>,
    /// The standard error, when the command's is a pipe: the same log as the output, and what a
    /// harness prints there that its standard output does not carry.
    errors: Option<mpsc::UnboundedReceiver<Vec<u8>>>,
    exit: oneshot::Receiver<ExitInfo>,
    stdin: Option<ChildStdin>,
}

/// Starts `command` from a thread that lives until the child ends: bubblewrap's `--die-with-parent`
/// follows the thread that started it, not the process. `merged` is the reading end of a pipe the
/// caller gave to both outputs; without it, the standard output is read, and the standard error
/// apart when the command's is a pipe.
fn spawn(mut command: Command, merged: Option<PipeReader>) -> Result<Process, std::io::Error> {
    command.process_group(0);
    let (started, start) = std_mpsc::sync_channel(1);
    let (exited, exit) = oneshot::channel();
    std::thread::Builder::new().name("wzdr-child".into()).spawn(move || {
        let spawned = command.spawn();
        // The command holds the writing ends of a merged pipe: the reader's end of file waits.
        drop(command);
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                let _ = started.send(Err(error));
                return;
            }
        };
        let pid = i32::try_from(child.id()).unwrap_or(0);
        let _ =
            started.send(Ok((pid, child.stdin.take(), child.stdout.take(), child.stderr.take())));
        let info = match child.wait() {
            Ok(status) => ExitInfo { code: status.code(), signal: status.signal() },
            Err(_) => ExitInfo { code: None, signal: None },
        };
        let _ = exited.send(info);
    })?;
    let (pid, stdin, stdout, stderr) = start
        .recv()
        .map_err(|_| std::io::Error::other("the thread that starts the process is gone"))??;
    let (sender, output) = mpsc::unbounded_channel();
    match (merged, stdout) {
        (Some(pipe), _) => read_lines(pipe, sender),
        (None, Some(stdout)) => read_lines(stdout, sender),
        (None, None) => {}
    }
    let errors = stderr.map(|pipe| {
        let (sender, errors) = mpsc::unbounded_channel();
        read_lines(pipe, sender);
        errors
    });
    Ok(Process { pid, start: crate::recover::start_time(pid), output, errors, exit, stdin })
}

fn read_lines(from: impl Read + Send + 'static, to: mpsc::UnboundedSender<Vec<u8>>) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(from);
        loop {
            let mut line = Vec::new();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if to.send(line).is_err() => break,
                Ok(_) => {}
            }
        }
    });
}

/// Sends `signal` to every process of the group `pgid`.
pub(crate) fn signal_group(pgid: i32, signal: i32) {
    // 0 would be our own group, and -1 every process we may signal.
    if pgid > 1 {
        // SAFETY: `kill` takes two integers and touches no memory of ours.
        unsafe {
            libc::kill(-pgid, signal);
        }
    }
}

/// Never returns without an instant.
async fn until(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// The command that runs `program`, inside the sandbox when there is a specification.
fn command_for(
    ctx: &Ctx,
    spec: Option<&SandboxSpec>,
    program: &Path,
    args: &[String],
) -> Result<Command, Error> {
    let Some(spec) = spec else {
        let mut command = Command::new(program);
        command.args(args);
        return Ok(command);
    };
    // Beside the sandbox's `/tmp`, where nothing inside can write.
    let scratch = spec.tmp.parent().unwrap_or(&spec.tmp).join("wrap");
    create_dir(&scratch)?;
    let wrapped = wrap(&ctx.backend(), spec, program, args, &scratch)
        .map_err(|e| Error::Internal(e.to_string()))?;
    for (path, content) in &wrapped.files {
        fs::write(path, content)
            .map_err(|e| Error::Internal(format!("cannot write {}: {e}", path.display())))?;
    }
    wrapped
        .command()
        .map_err(|e| Error::Internal(format!("cannot prepare the sandbox’s command: {e}")))
}

fn open_log(path: &Path) -> Result<File, Error> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| Error::Internal(format!("cannot open {}: {e}", path.display())))
}

/// How a sandboxed command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub exit: ExitInfo,
    pub timed_out: bool,
    pub stopped: bool,
    pub last_line: Option<String>,
}

/// Waits for a command nobody talks to, within `max_secs` and until `stop` turns true. Its whole
/// process group is gone when this returns.
async fn wait(
    mut process: Process,
    max_secs: u64,
    mut stop: Option<watch::Receiver<bool>>,
    mut line: impl FnMut(&[u8]),
) -> (ExitInfo, bool, bool) {
    let deadline = Instant::now() + Duration::from_secs(max_secs);
    let (mut timed_out, mut stopped) = (false, false);
    let (mut kill_at, mut drain_at) = (None, None);
    let (mut exit, mut open) = (None, true);
    let already = stop.as_ref().is_some_and(|s| *s.borrow());
    if already {
        stopped = true;
        signal_group(process.pid, libc::SIGTERM);
        kill_at = Some(Instant::now() + STOP_GRACE);
    }
    while exit.is_none() || (open && drain_at.is_some()) {
        let running = exit.is_none() && !timed_out && !stopped;
        tokio::select! {
            read = process.output.recv(), if open => match read {
                Some(bytes) => line(&bytes),
                None => open = false,
            },
            info = &mut process.exit, if exit.is_none() => {
                exit = Some(info.unwrap_or(ExitInfo { code: None, signal: None }));
                // What the leader left behind ends with it.
                signal_group(process.pid, libc::SIGKILL);
                drain_at = Some(Instant::now() + DRAIN);
            }
            changed = async {
                match stop.as_mut() {
                    Some(stop) => stop.wait_for(|stop| *stop).await.is_ok(),
                    None => std::future::pending().await,
                }
            }, if running => {
                if changed {
                    stopped = true;
                    signal_group(process.pid, libc::SIGTERM);
                    kill_at = Some(Instant::now() + STOP_GRACE);
                } else {
                    stop = None;
                }
            }
            () = sleep_until(deadline), if running => {
                timed_out = true;
                signal_group(process.pid, libc::SIGTERM);
                kill_at = Some(Instant::now() + STOP_GRACE);
            }
            () = until(kill_at), if exit.is_none() => {
                signal_group(process.pid, libc::SIGKILL);
                kill_at = None;
            }
            () = until(drain_at), if exit.is_some() => drain_at = None,
        }
    }
    (exit.unwrap_or(ExitInfo { code: None, signal: None }), timed_out, stopped)
}

/// Runs a command to its end, its two outputs appended to `log`.
pub async fn run_sandboxed(
    ctx: &Ctx,
    spec: Option<&SandboxSpec>,
    program: &Path,
    args: &[String],
    log: &Path,
    max_secs: u64,
    stop: watch::Receiver<bool>,
) -> Result<Finished, Error> {
    let mut command = command_for(ctx, spec, program, args)?;
    let failed = |e: std::io::Error| Error::Internal(format!("cannot start the command: {e}"));
    let (reader, writer) = std::io::pipe().map_err(failed)?;
    command.stdin(Stdio::null()).stdout(writer.try_clone().map_err(failed)?).stderr(writer);
    let mut log = open_log(log)?;
    let process = spawn(command, Some(reader)).map_err(failed)?;
    let mut last_line = None;
    let (exit, timed_out, stopped) = wait(process, max_secs, Some(stop), |bytes| {
        // A log that cannot be written does not stop the command it records.
        let _ = log.write_all(bytes);
        let text = String::from_utf8_lossy(bytes);
        if !text.trim().is_empty() {
            last_line = Some(text.trim_end().to_owned());
        }
    })
    .await;
    Ok(Finished { exit, timed_out, stopped, last_line })
}

/// A short command whose standard output is the answer.
pub async fn capture_sandboxed(
    ctx: &Ctx,
    spec: &SandboxSpec,
    program: &Path,
    args: &[String],
    max_secs: u64,
) -> Result<(ExitInfo, String), Error> {
    let mut command = command_for(ctx, Some(spec), program, args)?;
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let process = spawn(command, None)
        .map_err(|e| Error::Internal(format!("cannot start the command: {e}")))?;
    let mut output = Vec::new();
    let (exit, _, _) = wait(process, max_secs, None, |bytes| output.extend_from_slice(bytes)).await;
    Ok((exit, String::from_utf8_lossy(&output).into_owned()))
}

// ---- a run -------------------------------------------------------------------------------------

/// Why a run ends.
struct Ending {
    cause: EndCause,
    note: Option<String>,
    reset_at: Option<Timestamp>,
}

impl Ending {
    fn of(cause: EndCause) -> Ending {
        Ending { cause, note: None, reset_at: None }
    }

    fn because(cause: EndCause, note: impl ToString) -> Ending {
        Ending { cause, note: Some(note.to_string()), reset_at: None }
    }
}

/// What the end of a run has to undo or to report, kept outside the task that supervises it.
#[derive(Default)]
struct Held {
    /// The sum over the run's processes of each one's last count.
    usage: Usage,
    pgid: Option<i32>,
    /// The throw-away worktree of a review.
    review: Option<PathBuf>,
}

struct Prepared {
    project: Project,
    card: Card,
    role: Role,
    git: GitMounts,
    context: RunContext,
    /// The journal before the session, for what the session did.
    since: EventId,
}

/// What the nudge has come to.
#[derive(Default)]
struct Turns {
    nudges: u32,
    /// Nudged, and no turn since.
    unanswered: bool,
    /// A process was started to carry the nudge.
    respawned: bool,
}

enum Next {
    End(Ending),
    /// The harness left by itself and is owed its nudge: the session is resumed with it.
    Resume(String),
}

/// Follows a claimed work or review run to one of its three ends.
pub(crate) async fn run(ctx: Arc<Ctx>, claimed: Claimed) {
    let held = Arc::new(Mutex::new(Held::default()));
    let task = tokio::spawn(supervise(ctx.clone(), claimed.clone(), held.clone()));
    // Whatever happens inside, the end below is the only way out (GC8).
    let ending = match task.await {
        Ok(Ok(ending) | Err(ending)) => ending,
        Err(error) => {
            Ending::because(EndCause::Internal, format!("the supervisor stopped: {error}"))
        }
    };
    // Git and the removal of the run's folders block: not on a thread that serves the others. The
    // caller still waits, so the run stays live until its end is recorded.
    let id = claimed.run.id;
    if let Err(error) =
        tokio::task::spawn_blocking(move || finish(&ctx, &claimed, &held, ending)).await
    {
        tracing::error!(run = id, "the end of the run stopped: {error}");
    }
}

async fn supervise(
    ctx: Arc<Ctx>,
    claimed: Claimed,
    held: Arc<Mutex<Held>>,
) -> Result<Ending, Ending> {
    let mut prepared = {
        let (ctx, claimed, held) = (ctx.clone(), claimed.clone(), held.clone());
        tokio::task::spawn_blocking(move || prepare(&ctx, &claimed, &held))
            .await
            .map_err(|e| Ending::because(EndCause::Internal, e))??
    };
    let max = ctx.store.settings().map_err(internal)?.run_max_secs;
    let deadline = Instant::now() + Duration::from_secs(max);
    let mut turns = Turns::default();
    loop {
        match session(&ctx, &claimed, &held, &prepared, &mut turns, deadline).await? {
            Next::End(ending) => return Ok(ending),
            Next::Resume(session) => {
                prepared.context.resume = Some(session);
                NUDGE.clone_into(&mut prepared.context.first_message);
            }
        }
    }
}

fn internal(error: Error) -> Ending {
    Ending::because(EndCause::Internal, error)
}

fn workspace(error: impl ToString) -> Ending {
    Ending::because(EndCause::Workspace, error)
}

/// §10.2, step 1: the worktree, the context folder, what the harness adds to it.
fn prepare(ctx: &Ctx, claimed: &Claimed, held: &Mutex<Held>) -> Result<Prepared, Ending> {
    let (run, card) = (&claimed.run, claimed.card.clone());
    let since = ctx.store.last_event_id().map_err(internal)?;
    let project = ctx.project_of(&card).map_err(internal)?;
    let role = ctx
        .store
        .roles()
        .map_err(internal)?
        .into_iter()
        .find(|r| Some(&r.name) == run.role.as_ref())
        .ok_or_else(|| Ending::because(EndCause::Internal, "the run's role is gone"))?;
    let harness = run.harness.as_deref().unwrap_or_default();
    let adapter = ctx.harnesses.get(harness).ok_or_else(|| {
        Ending::because(EndCause::Launch, format!("there is no adapter `{harness}`"))
    })?;

    let repo = ctx.repo(&project).map_err(workspace)?;
    repo.ensure_excluded().map_err(workspace)?;
    create_dir(&ctx.objects_root()).map_err(workspace)?;
    let ws = repo.workspace(card.id, &ctx.objects_root());
    // A card's first run finds nothing of its own in the repository. What is there belongs to a card the
    // board lost (a restored backup): it is put away, not taken over.
    let first_run =
        ctx.store.runs(Some(card.id), false).map_err(internal)?.iter().all(|r| r.id == run.id);
    if first_run && let Some(kept) = repo.set_aside(&ws).map_err(workspace)? {
        tracing::warn!(
            card = card.id,
            "the work of a lost card with this number is kept on `{kept}`"
        );
    }
    repo.prepare(&ws).map_err(workspace)?;
    let (workdir, git) = match run.kind {
        RunKind::Review => {
            // The same folder for every review of the card (only one runs at a time): a harness may
            // bind a session to the folder it started in, and a later review resumes it. Not
            // `card-<id>`: git would name its admin folder after it, and take another card's.
            let at = ctx.home.join("review").join(format!("review-{}", card.id));
            lock(held).review = Some(at.clone());
            let tree = review_tree(&repo, card.id, &at).map_err(workspace)?;
            if let Some(live) = lock(&ctx.live).get_mut(&run.id) {
                live.reviewed = Some(tree.sha.clone());
            }
            (at, repo.review_mounts(&ws, &tree))
        }
        RunKind::Work | RunKind::Merge => (ws.path.clone(), repo.work_mounts(&ws, &role.name)),
    };

    // The card's kitchen is there for a run without a sandbox too.
    ctx.work_dir(&project, &card).map_err(workspace)?;
    let run_dir = ctx.run_dir(run.id);
    let context_dir = run_dir.join("context");
    create_dir(&context_dir).map_err(internal)?;
    if adapter.capabilities().steer == Steer::InboxFile {
        make_inbox(&run_dir).map_err(internal)?;
    }
    let skills = copy_skills(ctx, &role, &context_dir).map_err(internal)?;
    let comments = ctx.store.comments(card.id).map_err(internal)?;
    let resumed = since_last(ctx, claimed).map_err(internal)?;
    let files = spec_file(ctx, &project.slug, &context_dir).map_err(internal)?;
    let message =
        first_message(&card, &comments, &role, run.kind, &skills, &files, resumed.as_deref());
    fs::write(context_dir.join("prompt.md"), &message)
        .map_err(|e| Ending::because(EndCause::Internal, e))?;

    let mut env: Vec<(String, String)> = [
        ("WZDR_URL", ctx.server_url()),
        ("WZDR_TOKEN", claimed.token.clone()),
        ("WZDR_CARD", card.id.to_string()),
        ("WZDR_RUN", run.id.to_string()),
        ("WZDR_ROLE", role.name.clone()),
        ("WZDR_KIND", if run.kind == RunKind::Review { "review" } else { "work" }.to_owned()),
        ("WZDR_CONTEXT", context_dir.display().to_string()),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect();
    env.extend(git.env.iter().cloned());

    let context = RunContext {
        run: run.id,
        card: card.id,
        kind: run.kind,
        role: RoleSpec {
            name: role.name.clone(),
            instance: run.instance.unwrap_or(1),
            model: role.model.clone(),
            effort: role.effort.clone(),
            prompt: role.prompt.clone(),
        },
        workdir,
        run_dir,
        context_dir,
        first_message: message,
        resume: run.session.clone().filter(|_| adapter.capabilities().resume),
        sandboxed: run.sandboxed,
        env,
    };
    adapter.inject(&context).map_err(|e| Ending::because(EndCause::Launch, e))?;
    Ok(Prepared { project, card, role, git, context, since })
}

/// The folder the session's plug-in renames in, and the inbox in it, empty or as it is.
fn make_inbox(run_dir: &Path) -> Result<(), Error> {
    let inbox = run_dir.join(steer::INBOX);
    if let Some(folder) = inbox.parent() {
        create_dir(folder)?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(&inbox)
        .map(drop)
        .map_err(|e| Error::Internal(format!("cannot make {}: {e}", inbox.display())))
}

fn review_tree(repo: &Repo, card: i64, at: &Path) -> Result<wzdr_git::Detached, String> {
    let tip = repo.tip(card).map_err(|e| e.to_string())?;
    let tip = tip.ok_or_else(|| format!("card {card} has no branch to review"))?;
    repo.detach(at, &tip).map_err(|e| e.to_string())
}

/// The project's current specification as `spec.md` in the context folder, named to the session; none
/// when the project has no version (plan I3 §8). An agent reads it, never writes it.
fn spec_file(ctx: &Ctx, slug: &str, context: &Path) -> Result<Vec<ContextFile>, Error> {
    let spec = ctx.store.spec(slug)?;
    if spec.version == 0 {
        return Ok(Vec::new());
    }
    let path = context.join("spec.md");
    fs::write(&path, &spec.text)
        .map_err(|e| Error::Internal(format!("cannot write {}: {e}", path.display())))?;
    Ok(vec![ContextFile {
        what: format!("The project's specification, version {}", spec.version),
        path: path.display().to_string(),
        read: "when the card refers to it, or when two readings of the card are possible"
            .to_owned(),
    }])
}

/// The role's skills of its duty (`skills::for_role`'s choice), copied into the context folder.
fn copy_skills(ctx: &Ctx, role: &Role, context: &Path) -> Result<Vec<SkillRef>, Error> {
    let mut named = Vec::new();
    for skill in skills::selected(&ctx.home, role)? {
        let dir = context.join("skills").join(&skill.name);
        create_dir(&dir)?;
        let path = dir.join("SKILL.md");
        fs::write(&path, &skill.text)
            .map_err(|e| Error::Internal(format!("cannot write {}: {e}", path.display())))?;
        let path = path.display().to_string();
        named.push(SkillRef { name: skill.name, path, read: skill.read });
    }
    Ok(named)
}

/// What happened to the card since the session that is resumed.
fn since_last(ctx: &Ctx, claimed: &Claimed) -> Result<Option<String>, Error> {
    let card = &claimed.card;
    let previous = claimed.run.resumed_from.map(|id| ctx.store.run(id)).transpose()?;
    if let Some(cause) = card.returned_cause {
        return Ok(Some(format!(
            "The merge of your branch failed and the card is yours again. {} The last comments say \
             more.",
            cause.sentence()
        )));
    }
    if claimed.run.kind == RunKind::Work
        && card.rework_rounds > 0
        && let Some(reviewer) = &card.reviewed_by
    {
        let comments = ctx.store.comments(card.id)?;
        let verdict = comments.iter().rev().find(|c| c.author == *reviewer);
        let said = verdict.map(|c| format!(":\n\n{}", c.body)).unwrap_or_else(|| ".".to_owned());
        return Ok(Some(format!("The review asked for changes{said}")));
    }
    let Some(previous) = previous else { return Ok(None) };
    let ended = previous.ended_at.unwrap_or(previous.started_at);
    let answered = ctx
        .store
        .requests(Some(card.id), false)?
        .into_iter()
        .rev()
        .find(|r| r.answered_at.is_some_and(|at| at >= ended));
    if let Some(request) = answered
        && request.answer.is_some()
    {
        return Ok(Some(format!(
            "Your request « {} » was answered: {}",
            request.text,
            wzdr_core::text::answer_words(&request)
        )));
    }
    // A gesture the user did after the run ended: the thing the agent waited for.
    let filter = CardFilter { status: Some(Status::Done), ..Default::default() };
    let done =
        ctx.store.cards(&filter)?.into_iter().rev().find(|g| {
            g.gesture_for == Some(card.id) && g.validated_at.is_some_and(|at| at >= ended)
        });
    if let Some(gesture) = done {
        return Ok(Some(format!("The gesture « {} » is done.", gesture.title)));
    }
    Ok(previous.cause.map(|cause| cause.sentence().to_owned()))
}

/// What the board says the session delivered (§10.2, step 4): never what the harness says.
fn handed_over(ctx: &Ctx, claimed: &Claimed, since: EventId) -> Result<Option<EndCause>, Error> {
    let (run, id) = (claimed.run.id, claimed.card.id);
    let card = ctx.store.card(id)?;
    let (there, done_by_us) = match claimed.run.kind {
        RunKind::Review => (card.review_state.is_some(), "card.reviewed"),
        RunKind::Work | RunKind::Merge => (card.status == Status::Review, "card.moved"),
    };
    // The card may have moved on since: what the run did is in the journal.
    let events = ctx.store.events_after(since, usize::MAX)?;
    let did = events
        .iter()
        .any(|e| e.run_id == Some(run) && e.card_id == Some(id) && e.kind == done_by_us);
    if there || did {
        return Ok(Some(EndCause::Delivered));
    }
    let asked = ctx.store.requests(Some(id), true)?.iter().any(|r| r.run_id == Some(run));
    // A gesture this run posted and the card now waits for is an ask like any other.
    let waits_for = card.frozen.as_ref().map(|f| f.until_cards.as_slice()).unwrap_or_default();
    let gestured = events.iter().any(|e| {
        e.run_id == Some(run)
            && e.kind == "card.created"
            && e.card_id.is_some_and(|g| waits_for.contains(&g))
            && e.data["gesture_for"] == id
    });
    Ok((asked || gestured).then_some(EndCause::Asked))
}

/// The card is no longer where a run of this kind is wanted. Freezing is not that.
fn recalled(card: &Card, kind: RunKind) -> bool {
    card.archived_at.is_some()
        || match kind {
            RunKind::Review => card.status != Status::Review && card.review_state.is_none(),
            RunKind::Work | RunKind::Merge => {
                matches!(card.status, Status::Backlog | Status::Done)
            }
        }
}

/// A process of a run and what is being waited for from it.
struct Session<'a> {
    ctx: &'a Ctx,
    claimed: &'a Claimed,
    adapter: &'a dyn Harness,
    prepared: &'a Prepared,
    /// Where the session works, to name a file as the project does.
    places: Places,
    stdin: Arc<Mutex<Option<Stdin>>>,
    pgid: i32,
    /// Why it ends, once that is settled.
    ending: Option<Ending>,
    /// When a card that left is given up.
    recall_at: Option<Instant>,
    /// When a run that handed over and stays is ended, and as what.
    handover: Option<(Instant, EndCause)>,
    /// When a process asked to leave, or whose input is closed, is signalled.
    term_at: Option<Instant>,
    kill_at: Option<Instant>,
    told_frozen: bool,
}

impl Session<'_> {
    fn tell(&self, text: &str) {
        match self.adapter.capabilities().steer {
            Steer::Stdin => {
                if let Some(stdin) = lock(&self.stdin).as_ref() {
                    stdin.send(self.adapter.encode_message(text));
                }
            }
            Steer::InboxFile => {
                let inbox = self.prepared.context.run_dir.join(steer::INBOX);
                if let Err(error) = steer::append(&inbox, text) {
                    tracing::warn!(run = self.claimed.run.id, "the inbox is not written: {error}");
                }
            }
            Steer::None => {}
        }
    }

    fn close_input(&mut self) {
        *lock(&self.stdin) = None;
        self.term_at = Some(Instant::now() + STOP_GRACE);
    }

    /// The end is settled and the process is to finish on its own.
    fn settle(&mut self, ending: Ending) {
        self.ending = Some(ending);
        self.close_input();
    }

    /// The end is settled and the process is stopped.
    fn terminate(&mut self, ending: Option<Ending>) {
        if self.ending.is_none() {
            self.ending = ending;
        }
        self.term_at = None;
        signal_group(self.pgid, libc::SIGTERM);
        self.kill_at = Some(Instant::now() + STOP_GRACE);
    }

    /// The card changed: tell the session what concerns it.
    fn look(&mut self) -> Result<(), Error> {
        let card = self.ctx.store.card(self.claimed.card.id)?;
        match &card.frozen {
            Some(freeze) if !self.told_frozen => {
                self.told_frozen = true;
                self.tell(&format!(
                    "The card was frozen by {}: {}. Commit what is sound and end your turn.",
                    freeze.by, freeze.reason
                ));
            }
            Some(_) => {}
            None => self.told_frozen = false,
        }
        let gone = recalled(&card, self.claimed.run.kind)
            && handed_over(self.ctx, self.claimed, self.prepared.since)?.is_none();
        match (gone, self.recall_at) {
            (true, None) => {
                let grace = self.ctx.recall_grace_ms.load(Ordering::Relaxed);
                self.recall_at = Some(Instant::now() + Duration::from_millis(grace));
                self.tell(&format!(
                    "The card left the state this run was for. Stop what you are doing: the run \
                     is stopped in {} seconds.",
                    grace / 1000
                ));
            }
            (false, _) => self.recall_at = None,
            (true, Some(_)) => {}
        }
        // Handed over with its process still there: it has a grace to leave by itself.
        if self.handover.is_none()
            && let Some(cause) = handed_over(self.ctx, self.claimed, self.prepared.since)?
        {
            let grace = self.ctx.handover_grace_ms.load(Ordering::Relaxed);
            self.handover = Some((Instant::now() + Duration::from_millis(grace), cause));
        }
        Ok(())
    }

    /// §10.2, step 4.
    fn turn_ended(&mut self, ok: bool, failed: bool, turns: &mut Turns) -> Result<(), Error> {
        turns.unanswered = false;
        // The turn's end says what the run comes to: the grace of a hand-over is over.
        self.handover = None;
        if self.ending.is_some() {
            return Ok(());
        }
        if let Some(cause) = handed_over(self.ctx, self.claimed, self.prepared.since)? {
            self.settle(Ending::of(cause));
        } else if recalled(&self.ctx.store.card(self.claimed.card.id)?, self.claimed.run.kind) {
            self.settle(Ending::of(EndCause::Recalled));
        } else if !ok || failed {
            // The adapter says what went wrong, once the process is over.
            self.close_input();
        } else if self.told_frozen_now()? {
            self.settle(Ending::of(EndCause::Frozen));
        } else if turns.nudges < NUDGES {
            self.nudge(turns)?;
            if self.adapter.capabilities().steer == Steer::Stdin {
                self.tell(NUDGE);
            } else {
                self.close_input();
            }
        } else {
            self.settle(Ending::of(EndCause::NoDelivery));
        }
        Ok(())
    }

    /// Whether the card is frozen and the session told so. Looked at once more: the freeze may have
    /// come between the last look and the end of the turn.
    fn told_frozen_now(&mut self) -> Result<bool, Error> {
        self.look()?;
        Ok(self.told_frozen)
    }

    /// Whether the card is frozen, for a process that is gone: there is nobody left to tell.
    fn frozen(&self) -> Result<bool, Error> {
        Ok(self.ctx.store.card(self.claimed.card.id)?.frozen.is_some())
    }

    fn nudge(&self, turns: &mut Turns) -> Result<(), Error> {
        turns.nudges += 1;
        turns.unanswered = true;
        let (run, now) = (self.claimed.run.id, self.ctx.now());
        self.ctx.store.note_run(run, "run.nudged", json!({}), now)
    }

    /// The process left and nothing had settled the end (§10.2, step 6).
    fn exited(
        &mut self,
        state: &ParseState,
        exit: ExitInfo,
        turns: &mut Turns,
    ) -> Result<Next, Error> {
        let ending = match self.adapter.end(state, exit) {
            SessionEnd::Completed => {
                let kind = self.claimed.run.kind;
                if let Some(cause) = handed_over(self.ctx, self.claimed, self.prepared.since)? {
                    Ending::of(cause)
                } else if recalled(&self.ctx.store.card(self.claimed.card.id)?, kind) {
                    Ending::of(EndCause::Recalled)
                } else if self.frozen()? {
                    Ending::of(EndCause::Frozen)
                } else if !turns.respawned
                    && (turns.nudges < NUDGES || turns.unanswered)
                    && self.adapter.capabilities().resume
                    && let Some(session) = &state.session
                {
                    if !turns.unanswered {
                        self.nudge(turns)?;
                    }
                    turns.respawned = true;
                    return Ok(Next::Resume(session.clone()));
                } else {
                    Ending::of(EndCause::NoDelivery)
                }
            }
            SessionEnd::AuthFailed { detail } => Ending::because(EndCause::HarnessAuth, detail),
            SessionEnd::UsageLimit { reset_at, detail } => {
                Ending { cause: EndCause::HarnessLimit, note: Some(detail), reset_at }
            }
            SessionEnd::Blocked { tool, reason } => {
                // The board first, as for a completed session: a card handed over in spite of the
                // refusal was delivered.
                let kind = self.claimed.run.kind;
                if let Some(cause) = handed_over(self.ctx, self.claimed, self.prepared.since)? {
                    Ending::of(cause)
                } else if recalled(&self.ctx.store.card(self.claimed.card.id)?, kind) {
                    Ending::of(EndCause::Recalled)
                } else if self.frozen()? {
                    Ending::of(EndCause::Frozen)
                } else {
                    let note = format!("permission refused: {tool} — {reason}");
                    Ending::because(EndCause::Blocked, note)
                }
            }
            SessionEnd::ApiError { detail } | SessionEnd::Crashed { detail } => {
                // A session that dies while its recalled card gives it a grace was recalled: the
                // death says nothing of the harness.
                let kind = self.claimed.run.kind;
                if recalled(&self.ctx.store.card(self.claimed.card.id)?, kind)
                    && handed_over(self.ctx, self.claimed, self.prepared.since)?.is_none()
                {
                    Ending::of(EndCause::Recalled)
                } else {
                    Ending::because(EndCause::HarnessError, detail)
                }
            }
        };
        Ok(Next::End(ending))
    }
}

/// The command of one process of the run, and what is to be written to it first.
fn process_of(
    ctx: &Ctx,
    claimed: &Claimed,
    prepared: &Prepared,
    adapter: &dyn Harness,
) -> Result<(Command, Vec<u8>), Ending> {
    let host = ctx.host_for(adapter.id());
    let context = &prepared.context;
    // What this process needs, asked before its command: the adapter may write the file that names.
    let mut needs =
        adapter.run_needs(context, &host).map_err(|e| Ending::because(EndCause::Launch, e))?;
    if adapter.capabilities().steer == Steer::InboxFile {
        let folder = context.run_dir.join("steer");
        needs.mounts.push(Mount { host: folder.clone(), guest: folder, access: Access::ReadWrite });
        needs.env.push((
            steer::INBOX_VAR.to_owned(),
            context.run_dir.join(steer::INBOX).display().to_string(),
        ));
    }
    let spec = adapter.launch(context, &host).map_err(|e| {
        let cause = match e {
            wzdr_harness::HarnessError::NotLoggedIn(_) => EndCause::HarnessAuth,
            _ => EndCause::Launch,
        };
        Ending::because(cause, e)
    })?;
    let mut env = context.env.clone();
    for (name, value) in needs.env.iter().chain(&spec.env) {
        upsert(&mut env, name, value);
    }
    let command = if claimed.run.sandboxed {
        // A sandbox that was broken when the server started may be mended by now — the user installs
        // the package, or fixes the machine's setting: the launch that needs it looks for the
        // program again, so the next attempt finds the mended one at the latest.
        ctx.forget_failed_sandbox();
        let unavailable = |e: Error| Ending::because(EndCause::SandboxUnavailable, e);
        let sandbox = sandbox_spec(
            ctx,
            &SpecInput {
                project: &prepared.project,
                card: &prepared.card,
                run: claimed.run.id,
                workdir: &context.workdir,
                git: &prepared.git,
                network: prepared.role.network == wzdr_core::model::Network::Host,
                needs: Some(&needs),
                env: &env,
            },
        )
        .map_err(unavailable)?;
        command_for(ctx, Some(&sandbox), &spec.program, &spec.args).map_err(unavailable)?
    } else {
        let mut command = Command::new(&spec.program);
        command.args(&spec.args).current_dir(&context.workdir);
        // Nothing of an installation of the board the server may itself run under.
        for (name, _) in std::env::vars_os() {
            let name = name.to_string_lossy();
            if name.starts_with("WZDR_") || name.starts_with("GIT_") {
                command.env_remove(name.as_ref());
            }
        }
        if !env.iter().any(|(name, _)| name == "PATH") {
            let path = std::env::var("PATH").unwrap_or_default();
            env.push(("PATH".to_owned(), path));
        }
        if let Some(folder) = ctx.host.self_exe.parent() {
            prefix_path(&mut env, &folder.display().to_string());
        }
        command.envs(env);
        command
    };
    Ok((command, spec.stdin))
}

/// What the events of one line say, from either output: the session is stored as soon as it is
/// there, the usage replaces the last count, and the end of a turn is the board's to judge.
fn took(
    this: &mut Session<'_>,
    state: &mut ParseState,
    usage: &mut Usage,
    recorded: &mut Option<String>,
    turns: &mut Turns,
    events: Vec<SessionEvent>,
) -> Result<(), Error> {
    for event in events {
        match event {
            SessionEvent::Started { session } => {
                if recorded.as_ref() != Some(&session) {
                    this.ctx.store.set_run_session(
                        this.claimed.run.id,
                        &session,
                        this.ctx.now(),
                    )?;
                    *recorded = Some(session);
                }
            }
            SessionEvent::Usage(count) => *usage = count,
            SessionEvent::TurnEnded { ok } => {
                let failed = state.last_error.is_some();
                this.turn_ended(ok, failed, turns)?;
            }
            SessionEvent::Quota(reading) => {
                if let Err(error) = this.ctx.store.record_quota(
                    this.adapter.id(),
                    &reading,
                    QuotaSource::Stream,
                    this.ctx.now(),
                ) {
                    tracing::warn!(
                        run = this.claimed.run.id,
                        harness = this.adapter.id(),
                        window = %reading.name,
                        "quota not recorded: {error}"
                    );
                }
            }
            SessionEvent::Step(step) => {
                if let Some(live) = lock(&this.ctx.live).get_mut(&this.claimed.run.id) {
                    live.does(doing(&step, &this.places), this.ctx.now());
                }
            }
            SessionEvent::RateLimit { .. } | SessionEvent::Error(_) => {}
        }
    }
    Ok(())
}

/// One process of a run, from its start to its exit (§10.2, steps 2 to 7).
async fn session(
    ctx: &Ctx,
    claimed: &Claimed,
    held: &Mutex<Held>,
    prepared: &Prepared,
    turns: &mut Turns,
    deadline: Instant,
) -> Result<Next, Ending> {
    let run = claimed.run.id;
    let (stdin_slot, wake, stop, stop_cause) = {
        let live = lock(&ctx.live);
        let live = live.get(&run).ok_or_else(|| internal(Error::Internal("not live".into())))?;
        let stop = live.stop.subscribe();
        (live.stdin.clone(), live.wake.clone(), stop, live.stop_cause.clone())
    };
    let told_to_stop = || Ending::of(*stop_cause.get().unwrap_or(&EndCause::ByHuman));
    if *stop.borrow() {
        return Ok(Next::End(told_to_stop()));
    }
    let harness = claimed.run.harness.as_deref().unwrap_or_default();
    let adapter = ctx
        .harnesses
        .get(harness)
        .ok_or_else(|| Ending::because(EndCause::Launch, "the adapter is gone"))?;

    let (mut command, first) = process_of(ctx, claimed, prepared, adapter)?;
    let log_path = prepared.context.run_dir.join("log.jsonl");
    let mut log = open_log(&log_path).map_err(internal)?;
    // The standard error is a stream of its own — Hermes prints the session's id there from the
    // start — and it goes to the log as it did when the log was its file.
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let kept = adapter.capabilities().steer == Steer::Stdin;
    // Locked from before the process exists: whoever has heard from the session finds its input.
    let mut process = {
        let mut slot = lock(&stdin_slot);
        let mut process = spawn(command, None).map_err(|e| Ending::because(EndCause::Launch, e))?;
        *slot = process.stdin.take().and_then(|pipe| {
            let stdin = Stdin::new(pipe);
            if !first.is_empty() {
                stdin.send(first);
            }
            // A harness that is not told on its input sees it end once what the command holds is
            // written: the writer's thread drops the pipe when the last sender is gone.
            kept.then_some(stdin)
        });
        process
    };
    lock(held).pgid = Some(process.pid);
    // What the next start of the server kills, should this one die without ending the run.
    let identity = format!("{} {}\n", process.pid, process.start.as_deref().unwrap_or("-"));
    fs::write(prepared.context.run_dir.join("pid"), identity)
        .map_err(|e| Ending::because(EndCause::Internal, e))?;
    let mut this = Session {
        ctx,
        claimed,
        adapter,
        prepared,
        places: places(ctx, &prepared.project, &claimed.card, &claimed.run),
        stdin: stdin_slot,
        pgid: process.pid,
        ending: None,
        recall_at: None,
        handover: None,
        term_at: None,
        kill_at: None,
        told_frozen: false,
    };
    let mut state = ParseState::new();
    if let Some(session_id) = &prepared.context.resume {
        let stored = ctx.store.session_cost(claimed.card.id, session_id).map_err(internal)?;
        let in_run = lock(held).usage.cost_usd;
        state.cost_before = match (stored, in_run) {
            (Some(a), Some(b)) => Some(a + b),
            (a, b) => a.or(b),
        };
    }
    let mut usage = Usage::default();
    let mut recorded = claimed.run.session.clone();
    let (mut exit, mut open, mut drain_at) = (None, true, None);
    let mut errors = process.errors.take();
    let mut errors_open = errors.is_some();
    let mut stop = stop;
    let mut stopping = false;
    // What happened to the card while the run was being prepared.
    this.look().map_err(internal)?;

    while exit.is_none() || ((open || errors_open) && drain_at.is_some()) {
        let undecided = this.ending.is_none() && exit.is_none();
        tokio::select! {
            read = process.output.recv(), if open => {
                let Some(bytes) = read else {
                    open = false;
                    continue;
                };
                log.write_all(&bytes)
                    .map_err(|e| Ending::because(EndCause::Internal, e))?;
                state.now = ctx.now();
                let events = adapter.parse(&String::from_utf8_lossy(&bytes), &mut state);
                took(&mut this, &mut state, &mut usage, &mut recorded, turns, events)
                    .map_err(internal)?;
            }
            read = async {
                match errors.as_mut() {
                    Some(errors) => errors.recv().await,
                    None => std::future::pending().await,
                }
            }, if errors_open => {
                let Some(bytes) = read else {
                    errors_open = false;
                    continue;
                };
                log.write_all(&bytes)
                    .map_err(|e| Ending::because(EndCause::Internal, e))?;
                state.now = ctx.now();
                let events = adapter.parse_stderr(&String::from_utf8_lossy(&bytes), &mut state);
                took(&mut this, &mut state, &mut usage, &mut recorded, turns, events)
                    .map_err(internal)?;
            }
            info = &mut process.exit, if exit.is_none() => {
                exit = Some(info.unwrap_or(ExitInfo { code: None, signal: None }));
                // What the leader left behind ends with it.
                signal_group(process.pid, libc::SIGKILL);
                drain_at = Some(Instant::now() + DRAIN);
            }
            () = wake.notified(), if undecided => this.look().map_err(internal)?,
            changed = async { stop.wait_for(|stop| *stop).await.is_ok() }, if !stopping && exit.is_none() => {
                stopping = true;
                if changed {
                    this.terminate(Some(told_to_stop()));
                }
            }
            () = sleep_until(deadline), if undecided => {
                this.terminate(Some(Ending::of(EndCause::Timeout)));
            }
            () = until(this.recall_at), if undecided => {
                this.terminate(Some(Ending::of(EndCause::Recalled)));
            }
            () = until(this.handover.map(|(at, _)| at)), if undecided => {
                let ending = this.handover.map(|(_, cause)| Ending::of(cause));
                this.terminate(ending);
            }
            () = until(this.term_at), if exit.is_none() => this.terminate(None),
            () = until(this.kill_at), if exit.is_none() => {
                signal_group(process.pid, libc::SIGKILL);
                this.kill_at = None;
            }
            () = until(drain_at), if exit.is_some() => drain_at = None,
        }
    }
    *lock(&this.stdin) = None;
    add(&mut lock(held).usage, &usage);

    let exit = exit.unwrap_or(ExitInfo { code: None, signal: None });
    match this.ending.take() {
        Some(ending) => Ok(Next::End(ending)),
        None => this.exited(&state, exit, turns).map_err(internal),
    }
}

fn add(total: &mut Usage, more: &Usage) {
    total.input_tokens += more.input_tokens;
    total.output_tokens += more.output_tokens;
    total.cache_read_tokens += more.cache_read_tokens;
    total.cache_write_tokens += more.cache_write_tokens;
    total.cost_usd = match (total.cost_usd, more.cost_usd) {
        (Some(a), Some(b)) => Some(a + b),
        (a, b) => a.or(b),
    };
}

/// §10.2, step 8: what every run goes through, whatever its end.
fn finish(ctx: &Ctx, claimed: &Claimed, held: &Mutex<Held>, ending: Ending) {
    let run = claimed.run.id;
    let held = std::mem::take(&mut *lock(held));
    if let Some(pgid) = held.pgid {
        signal_group(pgid, libc::SIGKILL);
    }
    let repo = ctx.project_of(&claimed.card).and_then(|project| ctx.repo(&project));
    let mut head_sha = None;
    match &repo {
        Ok(repo) => {
            head_sha = repo.tip(claimed.card.id).unwrap_or_default();
            if let Some(review) = &held.review
                && let Err(error) = repo.discard(review)
            {
                tracing::warn!(run, "the review's worktree stays: {error}");
            }
        }
        Err(error) => tracing::warn!(run, "no repository at the end of the run: {error}"),
    }
    let run_dir = ctx.run_dir(run);
    if fs::metadata(run_dir.join(steer::INBOX)).is_ok_and(|m| m.len() > 0) {
        let data = json!({"comment_id": null, "delivered": false});
        if let Err(error) = ctx.store.note_run(run, "run.message", data, ctx.now()) {
            tracing::warn!(run, "{error}");
        }
    }
    clean_run_dir(&run_dir);
    let ending = RunEnding {
        cause: ending.cause,
        note: ending.note,
        // An agent's run ends by its session, never by the project's check.
        verify: None,
        reset_at: ending.reset_at,
        head_sha,
        usage: held.usage,
    };
    if let Err(error) = ctx.store.end_run(run, &ending, ctx.now()) {
        tracing::error!(run, "the run's end is not recorded: {error}");
    }
}

/// Removes what a run only needed while it lived: the log and the context stay.
pub(crate) fn clean_run_dir(run_dir: &Path) {
    for name in ["tmp", "wrap"] {
        let dir = run_dir.join(name);
        if fs::remove_dir_all(&dir).is_err() && dir.exists() {
            // An agent, or a build, may have left folders that refuse the removal.
            make_writable(&dir);
            if let Err(error) = fs::remove_dir_all(&dir) {
                tracing::warn!("{} stays: {error}", dir.display());
            }
        }
    }
    // Absent when the run never had a process.
    let _ = fs::remove_file(run_dir.join("pid"));
}

fn make_writable(dir: &Path) {
    let Ok(meta) = dir.symlink_metadata() else { return };
    if !meta.is_dir() {
        return;
    }
    let mut permissions = meta.permissions();
    permissions.set_mode(permissions.mode() | 0o700);
    let _ = fs::set_permissions(dir, permissions);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        make_writable(&entry.path());
    }
}
