//! Linux: the specification as a bubblewrap argument list.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{
    Access, Backend, Checked, GUEST_TMP, HIDDEN_FD, Mount, SandboxError, SandboxSpec, Wrapped,
    find_in_path, last_line, text,
};

const PROGRAM: &str = "bwrap";
/// The name, in the scratch folder, of the empty file bound over each masked file.
const EMPTY: &str = "empty";

/// The folders of the host's system, in the order they are mounted.
const SYSTEM_DIRS: [&str; 8] =
    ["/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32", "/etc"];
const RESOLV_CONF: &str = "/etc/resolv.conf";

pub(crate) fn detect() -> Backend {
    let Some(program) = find_in_path(PROGRAM) else {
        return Backend::Unavailable {
            detail: format!(
                "no sandbox program: `{PROGRAM}` is not in PATH. Install bubblewrap (the package \
                 is named `bubblewrap` on most distributions)"
            ),
        };
    };
    let version = Command::new(&program).arg("--version").stdin(Stdio::null()).output();
    match version {
        Ok(output) if output.status.success() => {
            let printed = String::from_utf8_lossy(&output.stdout);
            let version = printed.trim().trim_start_matches("bubblewrap").trim().to_owned();
            Backend::Bubblewrap { program, version }
        }
        Ok(output) => Backend::Unavailable {
            detail: format!(
                "bubblewrap is at {} but does not answer `--version`: {}",
                program.display(),
                last_line(&output)
            ),
        },
        Err(error) => Backend::Unavailable {
            detail: format!("bubblewrap is at {} but does not start: {error}", program.display()),
        },
    }
}

pub(crate) fn self_test(program: &Path) -> Result<(), SandboxError> {
    // A variable that is no secret, on a command line nothing else reads: no descriptor here.
    let mut args = head(false, &["--setenv", "PATH", "/usr/bin:/bin"], "/home/agent");
    args.extend(strings(["--tmpfs", GUEST_TMP]));
    read_only(&mut args, &system_mounts().iter().collect::<Vec<_>>())
        .map_err(|error| SandboxError::Unavailable(error.to_string()))?;
    args.extend(strings(["--chdir", "/", "--", "true"]));

    let output =
        Command::new(program).args(&args).stdin(Stdio::null()).output().map_err(|error| {
            SandboxError::Unavailable(format!("bubblewrap does not start: {error}"))
        })?;
    if output.status.success() {
        return Ok(());
    }
    Err(SandboxError::Unavailable(format!(
        "bubblewrap is installed but cannot start a sandbox: {}. Unprivileged user namespaces may \
         be disabled on this system",
        last_line(&output)
    )))
}

/// The arguments in the order bubblewrap applies them: what comes later covers what came before.
pub(crate) fn wrap(
    bwrap: &Path,
    spec: &SandboxSpec,
    checked: &Checked<'_>,
    program: &str,
    program_args: &[String],
    scratch: &Path,
) -> Result<Wrapped, SandboxError> {
    // The environment's values stay off the command line, which the whole host reads: bubblewrap
    // takes the `--setenv` from a descriptor, at the place it would have read them.
    let hidden: Vec<String> =
        spec.env.iter().flat_map(|(name, value)| strings(["--setenv", name, value])).collect();
    let from_descriptor: &[&str] = if hidden.is_empty() { &[] } else { &["--args", HIDDEN_FD] };
    let mut args = head(spec.network, from_descriptor, text(&spec.home)?);
    args.extend(strings(["--bind", text(&spec.tmp)?, GUEST_TMP]));
    read_only(&mut args, &checked.read_only)?;
    for mount in &checked.read_write {
        args.extend(strings(["--bind", text(&mount.host)?, text(&mount.guest)?]));
    }
    // A masked file reads empty: an empty file of the host over it. `/dev/null` would not do —
    // a bind forbids devices, and the file could not even be opened.
    let empty = scratch.join(EMPTY);
    for mask in &spec.masks {
        args.extend(strings(["--ro-bind", text(&empty)?, text(mask)?]));
    }
    args.extend(strings(["--chdir", text(&spec.chdir)?, "--", program]));
    args.extend(program_args.iter().cloned());
    let files = if spec.masks.is_empty() { Vec::new() } else { vec![(empty, String::new())] };
    Ok(Wrapped { program: bwrap.to_path_buf(), args, hidden, env: Vec::new(), files })
}

/// Namespaces, the death with the parent, the environment — cleared, then set by `environment`,
/// which bubblewrap applies in that order —, then `/proc`, `/dev` and the empty home.
fn head(network: bool, environment: &[&str], home: &str) -> Vec<String> {
    let mut args = strings(["--unshare-all"]);
    if network {
        args.push("--share-net".to_owned());
    }
    args.extend(strings(["--die-with-parent", "--new-session", "--clearenv"]));
    args.extend(environment.iter().map(|arg| (*arg).to_owned()));
    args.extend(strings(["--proc", "/proc", "--dev", "/dev", "--tmpfs", home]));
    args
}

/// Gives the program `command` spawns a descriptor that reads `arguments`, one after the other,
/// each ended by a NUL — what bubblewrap's `--args <fd>` takes — and returns its number.
///
/// The arguments are written to a file that exists in memory only. The descriptor is closed in
/// every other program this process starts; it is left open in this one alone, by a step that
/// runs in the child between `fork` and `exec`.
#[cfg(target_os = "linux")]
pub(crate) fn hand_over(command: &mut Command, arguments: &[String]) -> std::io::Result<i32> {
    use std::io::Write as _;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    use std::os::unix::process::CommandExt as _;

    // SAFETY: the name is a NUL-terminated literal, read during the call only.
    let made = unsafe { libc::memfd_create(c"wzdr-sandbox".as_ptr(), libc::MFD_CLOEXEC) };
    if made < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a descriptor the call above just opened, which nothing else owns.
    let mut file = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(made) });
    let mut bytes = Vec::new();
    for argument in arguments {
        bytes.extend_from_slice(argument.as_bytes());
        bytes.push(0);
    }
    file.write_all(&bytes)?;

    let number = file.as_raw_fd();
    // SAFETY: runs in the child between `fork` and `exec`, and makes two async-signal-safe calls
    // (`lseek`, `fcntl`) on a descriptor the closure owns; nothing is allocated — an error is the
    // number the system gave.
    unsafe {
        command.pre_exec(move || {
            // Read from the start, whatever was read before: a command may be spawned twice.
            let rewound = libc::lseek(file.as_raw_fd(), 0, libc::SEEK_SET);
            if rewound < 0 || libc::fcntl(file.as_raw_fd(), libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(number)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn hand_over(_command: &mut Command, _arguments: &[String]) -> std::io::Result<i32> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "bubblewrap runs on Linux only"))
}

/// A read-only mount is a bind — or a link, when its host path already shows at that very path
/// in the sandbox: the last mount applied over it sits at its own path. Binding it a second time
/// would give a second view of the same files, one that a mask or a mount put inside the first
/// would not reach.
fn read_only(args: &mut Vec<String>, mounts: &[&Mount]) -> Result<(), SandboxError> {
    for (index, mount) in mounts.iter().enumerate() {
        let over_host = mounts[..index].iter().rev().find(|m| mount.host.starts_with(&m.guest));
        let visible = over_host.is_some_and(|m| m.host == m.guest);
        let option = if visible && mount.host != mount.guest { "--symlink" } else { "--ro-bind" };
        args.extend(strings([option, text(&mount.host)?, text(&mount.guest)?]));
    }
    Ok(())
}

fn strings<const N: usize>(items: [&str; N]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

pub(crate) fn system_mounts() -> Vec<Mount> {
    mounts_of(&read_host())
}

/// What `system_mounts` reads of the host.
struct HostFacts {
    /// Each system folder the host has; with where it leads when it is a link.
    dirs: Vec<(PathBuf, Option<PathBuf>)>,
    /// Where `/etc/resolv.conf` leads, when it is a link.
    resolver: Option<PathBuf>,
}

fn read_host() -> HostFacts {
    let leads_to = |path: &Path| -> Option<PathBuf> {
        let is_link = path.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink());
        if is_link { path.canonicalize().ok() } else { None }
    };
    let dirs = SYSTEM_DIRS
        .iter()
        .map(Path::new)
        .filter(|dir| dir.is_dir())
        .map(|dir| (dir.to_path_buf(), leads_to(dir)))
        .collect();
    HostFacts { dirs, resolver: leads_to(Path::new(RESOLV_CONF)) }
}

fn mounts_of(host: &HostFacts) -> Vec<Mount> {
    let read = |host: &Path, guest: &Path| Mount {
        host: host.to_path_buf(),
        guest: guest.to_path_buf(),
        access: Access::ReadOnly,
    };
    let mut mounts: Vec<Mount> =
        host.dirs.iter().map(|(dir, target)| read(target.as_deref().unwrap_or(dir), dir)).collect();

    // A resolver's file kept outside what is already mounted (systemd-resolved keeps it under
    // `/run`): the file alone, never its folder. That folder also holds the resolver's socket,
    // through which a sandbox without network still had names resolved — measured.
    if let Some(file) = &host.resolver
        && !mounts.iter().any(|mount| file.starts_with(&mount.host))
    {
        mounts.push(read(file, file));
    }
    mounts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(dirs: &[(&str, Option<&str>)], resolver: Option<&str>) -> HostFacts {
        HostFacts {
            dirs: dirs
                .iter()
                .map(|(dir, to)| (PathBuf::from(dir), to.map(PathBuf::from)))
                .collect(),
            resolver: resolver.map(PathBuf::from),
        }
    }

    fn pairs(mounts: &[Mount]) -> Vec<(String, String)> {
        mounts
            .iter()
            .map(|mount| {
                assert_eq!(mount.access, Access::ReadOnly);
                (mount.host.display().to_string(), mount.guest.display().to_string())
            })
            .collect()
    }

    fn pair(host: &str, guest: &str) -> (String, String) {
        (host.to_owned(), guest.to_owned())
    }

    #[test]
    fn a_merged_usr_gives_links_and_the_resolver_its_file_alone() {
        let host = facts(
            &[("/usr", None), ("/bin", Some("/usr/bin")), ("/etc", None)],
            Some("/run/systemd/resolve/stub-resolv.conf"),
        );
        assert_eq!(
            pairs(&mounts_of(&host)),
            [
                pair("/usr", "/usr"),
                pair("/usr/bin", "/bin"),
                pair("/etc", "/etc"),
                pair(
                    "/run/systemd/resolve/stub-resolv.conf",
                    "/run/systemd/resolve/stub-resolv.conf"
                ),
            ]
        );
    }

    #[test]
    fn a_plain_bin_is_bound_at_its_own_path() {
        let host = facts(&[("/usr", None), ("/bin", None), ("/etc", None)], None);
        assert_eq!(
            pairs(&mounts_of(&host)),
            [pair("/usr", "/usr"), pair("/bin", "/bin"), pair("/etc", "/etc")]
        );
    }

    #[test]
    fn a_resolver_already_shown_adds_nothing() {
        let host = facts(&[("/usr", None), ("/etc", None)], Some("/etc/resolv.conf.real"));
        assert_eq!(pairs(&mounts_of(&host)), [pair("/usr", "/usr"), pair("/etc", "/etc")]);
    }

    #[test]
    fn the_host_of_this_test_has_a_system() {
        let mounts = system_mounts();
        assert!(mounts.iter().any(|mount| mount.guest == Path::new("/usr")), "{mounts:?}");
        assert!(mounts.iter().all(|mount| mount.host.exists()), "{mounts:?}");
        // beyond the system's folders, a file alone: never a folder that may hold a socket
        let extra = mounts
            .iter()
            .filter(|mount| !SYSTEM_DIRS.iter().any(|dir| mount.guest == Path::new(dir)));
        assert!(extra.clone().all(|mount| mount.host.is_file()), "{mounts:?}");
    }
}
