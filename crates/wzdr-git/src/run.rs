//! The one place that spawns `git` (GC2). No shell, `LC_ALL=C`, no inherited `GIT_*` variable.

use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::GitError;

/// Set on every call of the host. A hook or a file monitor may be named by a path relative to the
/// worktree, and the engine works in worktrees holding code that nobody has reviewed yet.
///
/// No automatic collection: it drops from the repository every object a card's store also holds,
/// which is what an import just packed, and the store is deleted right after.
const HOST_CONFIG: [&str; 8] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "gc.auto=0",
    "-c",
    "maintenance.auto=false",
];

/// Between two looks at a call that has a limit of time.
const POLL: Duration = Duration::from_millis(5);

/// One `git` call in the making.
pub(crate) struct Git {
    command: Command,
    args: Vec<OsString>,
    stdin: Option<Vec<u8>>,
    patience: Option<Duration>,
}

/// What a call that ran answered, whatever its exit code.
pub(crate) struct Output {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// A `git` call with `dir` as its current directory.
pub(crate) fn git(dir: &Path) -> Git {
    let mut command = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    command.env("LC_ALL", "C").current_dir(dir).args(HOST_CONFIG);
    Git { command, args: Vec::new(), stdin: None, patience: None }
}

impl Git {
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Git {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub fn args<S: AsRef<OsStr>>(mut self, args: impl IntoIterator<Item = S>) -> Git {
        self.args.extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    pub fn env(mut self, name: &str, value: impl AsRef<OsStr>) -> Git {
        self.command.env(name, value);
        self
    }

    pub fn stdin(mut self, bytes: Vec<u8>) -> Git {
        self.stdin = Some(bytes);
        self
    }

    /// A call that reaches a remote: it asks nothing of anybody, and after `patience` its whole
    /// group of processes is stopped, ssh included.
    pub fn remote(mut self, patience: Duration) -> Git {
        self.command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("SSH_ASKPASS", "/bin/false")
            .env("SSH_ASKPASS_REQUIRE", "force")
            .process_group(0);
        self.patience = Some(patience);
        self
    }

    fn described(&self) -> String {
        let words: Vec<_> = self.args.iter().map(|a| a.to_string_lossy()).collect();
        words.join(" ")
    }

    /// Runs the call. An error only when `git` could not be run at all.
    pub fn output(mut self) -> Result<Output, GitError> {
        let described = self.described();
        let failed = |error: std::io::Error| GitError::Command {
            args: described.clone(),
            code: None,
            stderr: error.to_string(),
        };
        let stdin = self.stdin.take();
        self.command
            .args(&self.args)
            .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = self.command.spawn().map_err(failed)?;
        // Written from a thread: `git` may fill its output before it has read all of its input.
        let writer = child.stdin.take().zip(stdin).map(|(mut pipe, bytes)| {
            std::thread::spawn(move || {
                // A git that stops reading says why in its exit code.
                let _ = pipe.write_all(&bytes);
            })
        });
        let output = match self.patience {
            None => child.wait_with_output().map_err(failed)?,
            Some(patience) => wait_within(child, patience, u64::MAX).map_err(failed)?,
        };
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        Ok(Output {
            code: output.status.code(),
            stdout: output.stdout,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    /// Runs the call and hands back its standard output; any exit code but 0 is an error.
    pub fn run(self) -> Result<Vec<u8>, GitError> {
        let described = self.described();
        let output = self.output()?;
        match output.code {
            Some(0) => Ok(output.stdout),
            code => Err(GitError::Command { args: described, code, stderr: output.stderr }),
        }
    }

    /// The first `max` bytes of the answer, and whether there was more. The call is stopped after
    /// `patience`, which is an error; an exit code but 0 is one too, unless the answer was cut.
    pub fn head(mut self, max: usize, patience: Duration) -> Result<(Vec<u8>, bool), GitError> {
        let described = self.described();
        let failed = |error: std::io::Error| GitError::Command {
            args: described.clone(),
            code: None,
            stderr: error.to_string(),
        };
        self.command
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let child = self.command.spawn().map_err(failed)?;
        // One byte more than asked for tells a cut answer from a whole one. The reader then closes
        // its end, and git, which has nobody to write to, leaves.
        let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
        let output = wait_within(child, patience, limit).map_err(failed)?;
        let mut stdout = output.stdout;
        let cut = stdout.len() > max;
        stdout.truncate(max);
        match output.status.code() {
            Some(0) => Ok((stdout, cut)),
            _ if cut => Ok((stdout, cut)),
            code => Err(GitError::Command {
                args: described,
                code,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            }),
        }
    }

    /// `run`, for an answer of one line.
    pub fn line(self) -> Result<String, GitError> {
        let stdout = self.run()?;
        Ok(String::from_utf8_lossy(&stdout).trim_end_matches('\n').to_owned())
    }
}

/// `wait_with_output` with a limit of time, and one of bytes on the standard output, which is closed
/// past it. The pipes are read from threads: a full one would stop git.
fn wait_within(
    mut child: Child,
    patience: Duration,
    max: u64,
) -> std::io::Result<std::process::Output> {
    fn drain(pipe: Option<impl Read + Send + 'static>, max: u64) -> thread::JoinHandle<Vec<u8>> {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(max).read_to_end(&mut bytes);
            }
            bytes
        })
    }
    let stdout = drain(child.stdout.take(), max);
    let stderr = drain(child.stderr.take(), u64::MAX);
    let deadline = Instant::now() + patience;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            // The group, by its leader's number; `kill` because no code here is `unsafe`.
            let group = format!("-{}", child.id());
            let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
            child.wait()?;
            return Err(std::io::Error::other(format!(
                "no answer in {} s: it was stopped",
                patience.as_secs()
            )));
        }
        thread::sleep(POLL);
    };
    let joined = |reader: thread::JoinHandle<Vec<u8>>| reader.join().unwrap_or_default();
    Ok(std::process::Output { status, stdout: joined(stdout), stderr: joined(stderr) })
}
