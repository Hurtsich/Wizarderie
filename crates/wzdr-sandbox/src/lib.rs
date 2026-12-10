//! A sandbox specification turned into a command.
//!
//! A [`SandboxSpec`] says what a program may see: the mounts, the files shown empty, the temporary
//! folder, the home, the whole environment, the network. [`wrap`] turns it into the command that
//! runs the program inside — a bubblewrap argument list on Linux, a seatbelt profile and its
//! `sandbox-exec` line on macOS. [`detect`] says which of the two the machine has, [`self_test`]
//! proves that it runs.
//!
//! What a caller has to know:
//!
//! - **The system is part of the specification.** `wrap` adds no mount of its own: the caller puts
//!   [`system_mounts`] first in [`SandboxSpec::mounts`]. That is what keeps `wrap` a function of its
//!   arguments — it reads nothing of the machine but whether the host paths it is given exist.
//! - **Order.** Read-only mounts are applied first, then read-write ones, each group in the order
//!   given. Before them come `/proc`, `/dev`, the empty home and `/tmp`. A mount that would cover
//!   something applied before it — the same guest path twice, a parent after its child, a
//!   read-only path inside a read-write one — is refused: it would silently undo the earlier one.
//! - **A path already visible is linked, not bound twice.** A read-only mount whose host path
//!   already shows at that very path in the sandbox is rendered as a link to it. That is how the
//!   `/bin` of a merged `/usr` comes out as the link it is on the host.
//! - **The parent that must not die is a thread.** Bubblewrap is started with `--die-with-parent`,
//!   and the kernel takes for the parent the *thread* that spawned it. Measured: a sandbox started
//!   from a thread that then ended was killed at once, the process still alive. Spawn the wrapped
//!   command from a thread that lives as long as the run — not from a pool thread that may idle out.
//! - **A mask covers a path, not a file.** A folder shown at a second place that is not a link to
//!   the first (a read-write mount, or one listed before the first) shows its files unmasked there.
//! - **Write [`Wrapped::files`] before spawning, on Linux too.** A masked file is an empty file of
//!   `scratch` bound over it — binding `/dev/null` there gives a file that cannot be opened, not an
//!   empty one. Keep `scratch` out of what the sandbox can write.
//! - **Bubblewrap sets `PWD`** to the working directory, after the environment was cleared: the
//!   program sees the specification's variables and that one.
//! - **Spawn [`Wrapped::command`], not the program and its arguments by hand.** A command line is
//!   read by every user of the host (`ps`, `/proc/<pid>/cmdline`), an environment by its owner
//!   alone — and the environment holds the run's token, the harness's. So no value of it is in
//!   [`Wrapped::args`]: bubblewrap reads its `--setenv` from a descriptor that `command` opens,
//!   `sandbox-exec` gets the variables as its own environment. Spawned by hand, bubblewrap stops
//!   on a descriptor that is no number. What the *program* is given as arguments shows on its
//!   command line like any other: never a secret there.

mod bwrap;
mod seatbelt;

use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The guest path of the temporary folder.
const GUEST_TMP: &str = "/tmp";

/// How a mount may be used from inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
}

/// A host path shown at a guest path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub host: PathBuf,
    pub guest: PathBuf,
    pub access: Access,
}

/// Everything a sandboxed program may see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSpec {
    /// Applied read-only first, then read-write; [`system_mounts`] first among them.
    pub mounts: Vec<Mount>,
    /// Files shown empty. Each must exist where it is mounted: nothing can be created in a
    /// read-only mount to hold the empty file.
    pub masks: Vec<PathBuf>,
    /// Host folder mounted as `/tmp`.
    pub tmp: PathBuf,
    /// Guest path of the empty home: `/home/agent`.
    pub home: PathBuf,
    /// The whole environment — nothing else is inherited.
    pub env: Vec<(String, String)>,
    /// `true`: the host's network.
    pub network: bool,
    pub chdir: PathBuf,
}

/// What a harness asks of the sandbox it runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxNeeds {
    pub mounts: Vec<Mount>,
    pub env: Vec<(String, String)>,
    pub network: bool,
}

/// The sandbox program of this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    Bubblewrap { program: PathBuf, version: String },
    Seatbelt { program: PathBuf },
    Unavailable { detail: String },
}

/// Stands in [`Wrapped::args`] for the number of the descriptor the sandbox program reads
/// [`Wrapped::hidden`] from: the number exists once [`Wrapped::command`] has opened it.
pub const HIDDEN_FD: &str = "<fd>";

/// A program wrapped in its sandbox: what to spawn — through [`Wrapped::command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrapped {
    pub program: PathBuf,
    /// The command line, which every user of the host can read: no value of the environment is
    /// in it. Bubblewrap's holds [`HIDDEN_FD`] where a descriptor's number goes.
    pub args: Vec<String>,
    /// More arguments, which the sandbox program reads from a descriptor instead of its command
    /// line: bubblewrap's `--setenv`, one for each variable. Empty for seatbelt.
    pub hidden: Vec<String>,
    /// The environment of the sandbox program's own process, whole: the specification's variables
    /// for `sandbox-exec`, whose program inherits them; nothing for bubblewrap.
    pub env: Vec<(String, String)>,
    /// Files to write before spawning: the seatbelt profile, the empty file of bubblewrap's masks.
    pub files: Vec<(PathBuf, String)>,
}

impl Wrapped {
    /// The command to spawn, once [`Wrapped::files`] are written: the program, its arguments with
    /// the descriptor's number in place, and [`Wrapped::env`] as its whole environment — nothing
    /// of the caller's is inherited.
    ///
    /// The descriptor is a file in memory that holds [`Wrapped::hidden`]. It belongs to the
    /// command: it is closed when the command is dropped, and the spawned program alone inherits
    /// it — bubblewrap closes it once read, before it starts the wrapped program.
    pub fn command(&self) -> std::io::Result<Command> {
        let mut command = Command::new(&self.program);
        command.env_clear().envs(self.env.iter().map(|(name, value)| (name, value)));
        if self.hidden.is_empty() {
            command.args(&self.args);
            return Ok(command);
        }
        let Some(slot) = self.args.iter().position(|arg| arg == HIDDEN_FD) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "arguments to hand through a descriptor, and no place for its number",
            ));
        };
        let number = bwrap::hand_over(&mut command, &self.hidden)?;
        command.args(&self.args[..slot]).arg(number.to_string()).args(&self.args[slot + 1..]);
        Ok(command)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SandboxError {
    /// The machine has no sandbox that runs; the sentence says why.
    #[error("{0}")]
    Unavailable(String),
    /// The specification cannot be honoured; the sentence names the path or the variable.
    #[error("{0}")]
    Spec(String),
}

/// Which sandbox program the machine has. Looks in `PATH`; never in the current directory.
pub fn detect() -> Backend {
    if cfg!(target_os = "macos") {
        seatbelt::detect()
    } else if cfg!(target_os = "linux") {
        bwrap::detect()
    } else {
        Backend::Unavailable {
            detail: "no sandbox is supported on this system: Linux uses bubblewrap, macOS \
                     sandbox-exec"
                .to_owned(),
        }
    }
}

/// Runs `true` in a minimal sandbox: detection finds a program, this proves that it works here.
pub fn self_test(backend: &Backend) -> Result<(), SandboxError> {
    match backend {
        Backend::Bubblewrap { program, .. } => bwrap::self_test(program),
        Backend::Seatbelt { program } => seatbelt::self_test(program),
        Backend::Unavailable { detail } => Err(SandboxError::Unavailable(detail.clone())),
    }
}

/// What a program needs of the host's system to run: `/usr`, `/etc`, `/bin` `/sbin` `/lib*` as the
/// host has them (a link stays a link), and the resolver's file when `/etc/resolv.conf` is a link
/// out of `/etc` — the file alone: its folder may hold the resolver's socket. Reads the host; goes
/// first in [`SandboxSpec::mounts`].
pub fn system_mounts() -> Vec<Mount> {
    if cfg!(target_os = "macos") { seatbelt::system_mounts() } else { bwrap::system_mounts() }
}

/// The command that runs `program` inside the sandbox `spec` describes.
///
/// The same input gives the same output: nothing is read but the existence of the host paths the
/// specification names. `scratch` is where the files of [`Wrapped::files`] go.
pub fn wrap(
    backend: &Backend,
    spec: &SandboxSpec,
    program: &Path,
    args: &[String],
    scratch: &Path,
) -> Result<Wrapped, SandboxError> {
    let (sandbox, bubblewrap) = match backend {
        Backend::Unavailable { detail } => {
            return Err(SandboxError::Unavailable(detail.clone()));
        }
        Backend::Bubblewrap { program, .. } => (program, true),
        Backend::Seatbelt { program } => (program, false),
    };
    let checked = check(spec)?;
    plain(scratch, "the folder of the sandbox's files")?;
    let program = text(program)?;
    if bubblewrap {
        bwrap::wrap(sandbox, spec, &checked, program, args, scratch)
    } else {
        seatbelt::wrap(sandbox, spec, &checked, program, args, scratch)
    }
}

/// `"bubblewrap"`, `"seatbelt"` or `"none"`.
pub fn backend_name(backend: &Backend) -> &'static str {
    match backend {
        Backend::Bubblewrap { .. } => "bubblewrap",
        Backend::Seatbelt { .. } => "seatbelt",
        Backend::Unavailable { .. } => "none",
    }
}

/// A specification both backends can render: its mounts in the order they are applied.
struct Checked<'a> {
    read_only: Vec<&'a Mount>,
    read_write: Vec<&'a Mount>,
}

/// The refusals of [`wrap`] that do not depend on the backend.
fn check(spec: &SandboxSpec) -> Result<Checked<'_>, SandboxError> {
    for mount in &spec.mounts {
        plain(&mount.host, "a mount's host path")?;
        plain(&mount.guest, "a mount's guest path")?;
        if !mount.host.exists() {
            return Err(spec_error(format!(
                "the host path of a mount does not exist: {}",
                mount.host.display()
            )));
        }
    }
    for mask in &spec.masks {
        plain(mask, "a masked file")?;
    }
    plain(&spec.tmp, "the temporary folder")?;
    plain(&spec.home, "the home")?;
    plain(&spec.chdir, "the working directory")?;
    if !spec.tmp.is_dir() {
        return Err(spec_error(format!(
            "the temporary folder is not a folder of the host: {}",
            spec.tmp.display()
        )));
    }
    for (name, value) in &spec.env {
        if name.is_empty() || name.contains(['=', '\0']) || value.contains('\0') {
            return Err(spec_error(format!("not an environment variable: {name:?}")));
        }
    }

    let of = |access: Access| -> Vec<&Mount> {
        spec.mounts.iter().filter(|mount| mount.access == access).collect()
    };
    let checked = Checked { read_only: of(Access::ReadOnly), read_write: of(Access::ReadWrite) };

    // What is applied, in order. A later entry at or above an earlier one would cover it.
    let mut applied: Vec<&Path> =
        vec![Path::new("/proc"), Path::new("/dev"), &spec.home, Path::new(GUEST_TMP)];
    for mount in checked.read_only.iter().chain(&checked.read_write) {
        if let Some(covered) = applied.iter().find(|earlier| earlier.starts_with(&mount.guest)) {
            return Err(spec_error(format!(
                "the mount at {} would cover {}, which is applied before it: list a parent before \
                 its children, and no read-only path inside a read-write one",
                mount.guest.display(),
                covered.display()
            )));
        }
        applied.push(&mount.guest);
    }
    Ok(checked)
}

/// An absolute path with no `..`, that is text.
fn plain(path: &Path, what: &str) -> Result<(), SandboxError> {
    let whole = path.is_absolute() && !path.components().any(|part| part == Component::ParentDir);
    if !whole {
        return Err(spec_error(format!(
            "{what} must be absolute and without `..`: {}",
            path.display()
        )));
    }
    text(path).map(|_| ())
}

fn text(path: &Path) -> Result<&str, SandboxError> {
    path.to_str()
        .filter(|text| !text.contains('\0'))
        .ok_or_else(|| spec_error(format!("a path is not text: {}", path.display())))
}

fn spec_error(sentence: String) -> SandboxError {
    SandboxError::Spec(sentence)
}

/// The first `name` of `PATH` that is a file. Relative and empty entries are skipped: a sandbox
/// program is never taken from the current directory.
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|candidate| candidate.is_file())
}

/// The last line a failed program wrote, for a sentence that says why.
fn last_line(output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("no message");
    format!("{} ({})", line.trim(), output.status)
}
