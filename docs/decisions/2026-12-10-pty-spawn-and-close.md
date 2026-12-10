# Spawning and closing the lead's PTY session

Two choices in `crates/wzdr-pty/src/lib.rs` that the plan of I1 (§11.2) leaves open.

1. **Spawning with `std::process::Command` instead of `portable-pty::CommandBuilder`.** `portable-pty` opens,
   resizes, and owns the PTY master/slave pair (`native_pty_system().openpty`), while the child process is
   spawned through `std::process::Command` with `env_clear()` and a `pre_exec` hook (`setsid` and
   `TIOCSCTTY`). `portable-pty`'s `CommandBuilder` injects `SHELL` into the child environment even after
   clearing variables, which violates the requirement that the child sees only `command.env` plus
   `TERM=xterm-256color`. Using `std::process::Command` also gives direct access to `try_wait()` and the
   session leader PID for `kill(-pgid, SIGHUP)` without risking PID reuse after reaping.
2. **Non-blocking master I/O with a self-pipe (`poll` + `O_NONBLOCK`).** The reader and writer duplicate the
   master file descriptor with `O_NONBLOCK` and wait in `libc::poll` alongside a `std::io::pipe()` stop
   signal, instead of blocking in `read()` or holding a writer mutex across `write_all()`. Closing the
   session writes to and drops the stop pipe, waking both the reader thread and any blocked writer
   immediately: `close()` and `Drop` stay bounded even when a grandchild still holds the slave tty open or
   a full kernel buffer blocks `write()`, `on_data` stops before `close()` returns, and `close()` still
   delivers `SIGHUP` while a write is stalled. During write polling, `POLLHUP`, `POLLERR`, and `POLLNVAL`
   return `PtyError::Closed` once all slave descriptors are gone instead of spinning on `WouldBlock`, while
   the reader still drains pending `POLLIN` bytes before exiting on hangup.
