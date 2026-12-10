//! A pseudo-terminal session for the lead's terminal.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{PipeReader, PipeWriter, Read, Write, pipe};
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use portable_pty::{MasterPty, PtySize as PortablePtySize, native_pty_system};

/// Maximum number of output bytes kept in the session's scroll-back ring.
pub const SCROLLBACK_BYTES: usize = 256 * 1024;

const READ_BUF_BYTES: usize = 8192;
const CLOSE_WAIT_MAX: Duration = Duration::from_millis(500);
const CLOSE_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Dimensions of a pseudo-terminal in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

/// Command specification for spawning a child process inside a pseudo-terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PtyCommand {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
}

/// Errors produced while spawning or operating a pseudo-terminal session.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PtyError {
    #[error("failed to spawn PTY command: {0}")]
    Spawn(String),
    #[error("PTY I/O error: {0}")]
    Io(String),
    #[error("PTY session is closed")]
    Closed,
}

/// Interactive pseudo-terminal session with a bounded scroll-back ring.
pub struct PtySession {
    pid: u32,
    closed: Arc<AtomicBool>,
    stop_tx: Mutex<Option<PipeWriter>>,
    stop_rx: Arc<PipeReader>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Option<Arc<File>>>,
    write_io: Mutex<()>,
    scrollback: Arc<Mutex<VecDeque<u8>>>,
    child: Arc<Mutex<Option<Child>>>,
    exit_code: Arc<Mutex<Option<i32>>>,
    reader: Mutex<Option<JoinHandle<()>>>,
}

impl PtySession {
    /// Spawns `command` inside a fresh pseudo-terminal of `size` and streams output to `on_data`.
    #[allow(clippy::type_complexity)]
    pub fn spawn(
        command: &PtyCommand,
        size: PtySize,
        on_data: Box<dyn FnMut(&[u8]) + Send + 'static>,
    ) -> Result<PtySession, PtyError> {
        let resolved_program = resolve_program(&command.program, &command.env)?;

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(to_portable_size(size))
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        let mut reader = clone_master_file(&*pair.master)?;
        let writer = Arc::new(clone_master_file(&*pair.master)?);
        let tty_path = pair
            .master
            .tty_name()
            .ok_or_else(|| PtyError::Spawn("PTY master has no tty name".to_string()))?;

        let slave_stdin = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY)
            .open(&tty_path)
            .map_err(|e| PtyError::Spawn(e.to_string()))?;
        let slave_stdout = slave_stdin.try_clone().map_err(|e| PtyError::Spawn(e.to_string()))?;
        let slave_stderr = slave_stdin.try_clone().map_err(|e| PtyError::Spawn(e.to_string()))?;

        let mut cmd = Command::new(&resolved_program);
        cmd.arg0(&command.program);
        cmd.args(&command.args);
        cmd.current_dir(&command.cwd);
        cmd.env_clear();
        for (key, value) in &command.env {
            cmd.env(key, value);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.stdin(Stdio::from(slave_stdin));
        cmd.stdout(Stdio::from(slave_stdout));
        cmd.stderr(Stdio::from(slave_stderr));

        // SAFETY: Runs in the child process between `fork()` and `exec()`. Only async-signal-safe
        // POSIX calls (`signal`, `sigemptyset`, `sigprocmask`, `setsid`, `ioctl`) are made with
        // valid arguments and checked error returns.
        unsafe {
            cmd.pre_exec(|| {
                for signo in [
                    libc::SIGCHLD,
                    libc::SIGHUP,
                    libc::SIGINT,
                    libc::SIGQUIT,
                    libc::SIGTERM,
                    libc::SIGALRM,
                ] {
                    libc::signal(signo, libc::SIG_DFL);
                }
                let mut empty_set: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut empty_set);
                libc::sigprocmask(libc::SIG_SETMASK, &empty_set, std::ptr::null_mut());

                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                // `TIOCSCTTY` type differs across Unix targets (`c_int` vs `c_ulong`).
                #[allow(clippy::cast_lossless)]
                if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let child = cmd.spawn().map_err(|e| PtyError::Spawn(e.to_string()))?;
        drop(pair.slave);
        set_nonblocking(reader.as_raw_fd())?;
        let (stop_rx, stop_tx) = pipe().map_err(|e| PtyError::Spawn(e.to_string()))?;
        let stop_rx = Arc::new(stop_rx);

        let pid = child.id();
        let closed = Arc::new(AtomicBool::new(false));
        let scrollback = Arc::new(Mutex::new(VecDeque::with_capacity(SCROLLBACK_BYTES)));
        let child_slot = Arc::new(Mutex::new(Some(child)));
        let exit_code = Arc::new(Mutex::new(None));

        let reader_closed = Arc::clone(&closed);
        let reader_stop_rx = Arc::clone(&stop_rx);
        let reader_scrollback = Arc::clone(&scrollback);
        let reader_child = Arc::clone(&child_slot);
        let reader_exit = Arc::clone(&exit_code);
        let reader_thread = std::thread::Builder::new()
            .name("wzdr-pty-reader".to_string())
            .spawn(move || {
                let mut on_data = on_data;
                let mut buf = [0u8; READ_BUF_BYTES];
                loop {
                    if reader_closed.load(Ordering::Acquire) {
                        break;
                    }
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if reader_closed.load(Ordering::Acquire) {
                                break;
                            }
                            let chunk = &buf[..n];
                            {
                                let mut ring = lock_unpoison(&reader_scrollback);
                                push_scrollback(&mut ring, chunk);
                            }
                            on_data(chunk);
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            match wait_ready(
                                reader.as_raw_fd(),
                                libc::POLLIN,
                                reader_stop_rx.as_raw_fd(),
                            ) {
                                Ok(true) => continue,
                                Ok(false) | Err(_) => break,
                            }
                        }
                        Err(_) => break,
                    }
                }
                let _ = poll_child_exit(&reader_child, &reader_exit);
            })
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        Ok(PtySession {
            pid,
            closed,
            stop_tx: Mutex::new(Some(stop_tx)),
            stop_rx,
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(Some(writer)),
            write_io: Mutex::new(()),
            scrollback,
            child: child_slot,
            exit_code,
            reader: Mutex::new(Some(reader_thread)),
        })
    }

    /// Writes bytes to the pseudo-terminal input.
    pub fn write(&self, data: &[u8]) -> Result<(), PtyError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(PtyError::Closed);
        }
        let writer = {
            let guard = lock_unpoison(&self.writer);
            let Some(writer) = guard.as_ref() else {
                return Err(PtyError::Closed);
            };
            Arc::clone(writer)
        };
        let _io_guard = lock_unpoison(&self.write_io);
        let mut offset = 0;
        while offset < data.len() {
            if self.closed.load(Ordering::Acquire) {
                return Err(PtyError::Closed);
            }
            match (&*writer).write(&data[offset..]) {
                Ok(0) => return Err(PtyError::Io("wrote 0 bytes to PTY".to_string())),
                Ok(n) => offset += n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    if !wait_ready(writer.as_raw_fd(), libc::POLLOUT, self.stop_rx.as_raw_fd())? {
                        return Err(PtyError::Closed);
                    }
                }
                Err(err) => return Err(map_io_error(err)),
            }
        }
        Ok(())
    }

    /// Updates the kernel terminal window size and notifies the foreground process group.
    pub fn resize(&self, size: PtySize) -> Result<(), PtyError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(PtyError::Closed);
        }
        let guard = lock_unpoison(&self.master);
        let Some(master) = guard.as_ref() else {
            return Err(PtyError::Closed);
        };
        master.resize(to_portable_size(size)).map_err(|e| PtyError::Io(e.to_string()))
    }

    /// Returns up to the latest [`SCROLLBACK_BYTES`] of terminal output.
    pub fn scrollback(&self) -> Vec<u8> {
        let ring = lock_unpoison(&self.scrollback);
        let (front, back) = ring.as_slices();
        let mut out = Vec::with_capacity(front.len() + back.len());
        out.extend_from_slice(front);
        out.extend_from_slice(back);
        out
    }

    /// Returns the child's exit code once it has terminated, or `None` while still running.
    pub fn exit_code(&self) -> Option<i32> {
        poll_child_exit(&self.child, &self.exit_code)
    }

    /// Hangs up the pseudo-terminal (`SIGHUP`), idempotently.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(mut stop_tx) = lock_unpoison(&self.stop_tx).take() {
            let _ = stop_tx.write(&[1]);
        }
        *lock_unpoison(&self.writer) = None;
        *lock_unpoison(&self.master) = None;

        if let Some(handle) = lock_unpoison(&self.reader).take()
            && handle.thread().id() != std::thread::current().id()
        {
            let _ = handle.join();
        }

        // Only signal while the child has not yet been reaped, preventing any PID-reuse hazard.
        if poll_child_exit(&self.child, &self.exit_code).is_none()
            && let Ok(pgid) = libc::pid_t::try_from(self.pid)
        {
            // SAFETY: `pgid` is the positive PID/PGID of the un-reaped child session leader;
            // signaling `-pgid` targets its process group, and `ESRCH` if it just exited is ignored.
            let rc = unsafe { libc::kill(-pgid, libc::SIGHUP) };
            if rc != 0 {
                // SAFETY: `pgid` is the positive PID of the un-reaped child process.
                let _ = unsafe { libc::kill(pgid, libc::SIGHUP) };
            }

            let deadline = Instant::now() + CLOSE_WAIT_MAX;
            while poll_child_exit(&self.child, &self.exit_code).is_none() {
                if Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(CLOSE_POLL_INTERVAL);
            }
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.close();
    }
}

fn to_portable_size(size: PtySize) -> PortablePtySize {
    PortablePtySize { rows: size.rows, cols: size.cols, pixel_width: 0, pixel_height: 0 }
}

fn clone_master_file(master: &dyn MasterPty) -> Result<File, PtyError> {
    let raw_fd = master
        .as_raw_fd()
        .ok_or_else(|| PtyError::Spawn("PTY master has no raw file descriptor".to_string()))?;
    // SAFETY: `raw_fd` is owned by `master`, which remains alive for the duration of this borrow;
    // `try_clone_to_owned` duplicates it into an independent `OwnedFd` with `FD_CLOEXEC`.
    let borrowed = unsafe { BorrowedFd::borrow_raw(raw_fd) };
    let owned = borrowed.try_clone_to_owned().map_err(|e| PtyError::Spawn(e.to_string()))?;
    Ok(File::from(owned))
}

fn set_nonblocking(fd: RawFd) -> Result<(), PtyError> {
    // SAFETY: `fd` is a valid open file descriptor; `F_GETFL` and `F_SETFL` are valid
    // `fcntl` commands on an open descriptor.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags == -1 {
            return Err(PtyError::Spawn(std::io::Error::last_os_error().to_string()));
        }
        if libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) == -1 {
            return Err(PtyError::Spawn(std::io::Error::last_os_error().to_string()));
        }
    }
    Ok(())
}

fn wait_ready(fd: RawFd, events: libc::c_short, stop_fd: RawFd) -> Result<bool, PtyError> {
    let mut fds = [
        libc::pollfd { fd, events, revents: 0 },
        libc::pollfd { fd: stop_fd, events: libc::POLLIN, revents: 0 },
    ];
    loop {
        // SAFETY: `fds` points to two valid `pollfd` structs with open file descriptors `fd` and
        // `stop_fd` that outlive this call.
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(PtyError::Io(err.to_string()));
        }
        if fds[1].revents != 0 {
            return Ok(false);
        }
        let revents = fds[0].revents;
        let hung_up = (revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0;
        // For writes, any hangup or error means no slave can drain the PTY buffer; returning
        // `false` avoids busy-looping on `POLLHUP` + `WouldBlock` once the child has exited.
        if (events & libc::POLLOUT) != 0 && hung_up {
            return Ok(false);
        }
        if (revents & events) != 0 {
            return Ok(true);
        }
        if hung_up {
            return Ok(false);
        }
    }
}

fn map_io_error(err: std::io::Error) -> PtyError {
    if err.kind() == std::io::ErrorKind::BrokenPipe || err.raw_os_error() == Some(libc::EIO) {
        PtyError::Closed
    } else {
        PtyError::Io(err.to_string())
    }
}

fn resolve_program(program: &str, env: &[(String, String)]) -> Result<PathBuf, PtyError> {
    if program.is_empty() {
        return Err(PtyError::Spawn("program path is empty".to_string()));
    }
    let path = Path::new(program);
    if program.contains('/') || path.components().count() > 1 {
        return Ok(path.to_path_buf());
    }

    let search_path = env
        .iter()
        .rfind(|(k, _)| k == "PATH")
        .map(|(_, v)| std::ffi::OsString::from(v))
        .or_else(|| std::env::var_os("PATH"));

    if let Some(paths) = search_path {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(program);
            if is_executable_file(&candidate) {
                return Ok(candidate);
            }
        }
    }

    Err(PtyError::Spawn(format!("program not found in PATH: {program}")))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file() && (meta.permissions().mode() & 0o111) != 0
}

fn push_scrollback(ring: &mut VecDeque<u8>, chunk: &[u8]) {
    if chunk.len() >= SCROLLBACK_BYTES {
        ring.clear();
        ring.extend(&chunk[chunk.len() - SCROLLBACK_BYTES..]);
        return;
    }
    let excess = (ring.len() + chunk.len()).saturating_sub(SCROLLBACK_BYTES);
    if excess > 0 {
        ring.drain(..excess);
    }
    ring.extend(chunk);
}

fn poll_child_exit(
    child_slot: &Mutex<Option<Child>>,
    exit_code: &Mutex<Option<i32>>,
) -> Option<i32> {
    if let Some(code) = *lock_unpoison(exit_code) {
        return Some(code);
    }
    let status = {
        let mut guard = lock_unpoison(child_slot);
        let child = guard.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                *guard = None;
                status
            }
            Ok(None) | Err(_) => return None,
        }
    };
    let code = status_to_exit_code(status);
    let mut exit_guard = lock_unpoison(exit_code);
    *exit_guard = Some(code);
    Some(code)
}

fn status_to_exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| status.signal().map_or(1, |sig| 128 + sig))
}

fn lock_unpoison<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}
