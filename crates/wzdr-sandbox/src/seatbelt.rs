//! macOS: the specification as a seatbelt profile.
//!
//! **Written, not verified.** No Mac ran this profile: it is generated and compared with a golden
//! file, nothing more. What differs from Linux, because macOS has no mount namespace:
//!
//! - a path is where the host has it — a mount at another path than its own is refused;
//! - a path that must be absent is denied, not hidden — and only its content: reaching a path
//!   takes the right to look at every folder above it, so the profile lets any path's metadata
//!   (that it exists, its size, its dates) be read;
//! - the temporary folder is named by `TMPDIR`, and the home must be a folder the caller made;
//! - `sandbox-exec` neither clears the environment nor changes directory: the wrapped command does
//!   both itself (`/bin/sh` for the directory, `/usr/bin/env -i` for the variables);
//! - seatbelt compares real paths: the caller gives them resolved (`/private/etc`, not `/etc`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Access, Backend, Checked, Mount, SandboxError, SandboxSpec, find_in_path, last_line};
use crate::{spec_error, text};

const PROGRAM: &str = "sandbox-exec";
/// The profile's name in the scratch folder.
const PROFILE: &str = "sandbox.sb";

/// What a command-line program needs besides files. Unverified, like the rest of the profile.
const PREAMBLE: &str = r#"(version 1)
(deny default)
(allow process-exec)
(allow process-fork)
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow file-read-metadata)
(allow mach-lookup
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.notification_center")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.trustd.agent"))
(allow file-read* file-write*
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/random") (literal "/dev/urandom"))
"#;

/// The folders of macOS a program needs to run, resolved.
const SYSTEM_DIRS: [&str; 7] =
    ["/usr", "/bin", "/sbin", "/System", "/Library", "/private/etc", "/private/var/db"];

pub(crate) fn detect() -> Backend {
    match find_in_path(PROGRAM) {
        Some(program) => Backend::Seatbelt { program },
        None => Backend::Unavailable {
            detail: format!(
                "no sandbox program: `{PROGRAM}` is not in PATH. It is part of macOS, in /usr/bin"
            ),
        },
    }
}

pub(crate) fn self_test(program: &Path) -> Result<(), SandboxError> {
    let output = Command::new(program)
        .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| SandboxError::Unavailable(format!("{PROGRAM} does not start: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    Err(SandboxError::Unavailable(format!(
        "{PROGRAM} cannot start a sandbox: {}",
        last_line(&output)
    )))
}

pub(crate) fn system_mounts() -> Vec<Mount> {
    SYSTEM_DIRS
        .iter()
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
        .map(|dir| Mount { host: dir.clone(), guest: dir, access: Access::ReadOnly })
        .collect()
}

pub(crate) fn wrap(
    sandbox_exec: &Path,
    spec: &SandboxSpec,
    checked: &Checked<'_>,
    program: &str,
    program_args: &[String],
    scratch: &Path,
) -> Result<crate::Wrapped, SandboxError> {
    if !scratch.is_absolute() {
        return Err(spec_error(format!(
            "the folder of the profile must be absolute: {}",
            scratch.display()
        )));
    }
    let file = scratch.join(PROFILE);

    // sandbox-exec starts the program where it is and with the environment it has: a shell moves
    // to the working directory, `env -i` leaves nothing but the specification's variables.
    let mut args = vec!["-f".to_owned(), text(&file)?.to_owned()];
    args.extend(["/bin/sh", "-c", r#"cd "$0" && exec "$@""#].map(str::to_owned));
    args.push(text(&spec.chdir)?.to_owned());
    args.extend(["/usr/bin/env", "-i"].map(str::to_owned));
    args.extend(spec.env.iter().map(|(name, value)| format!("{name}={value}")));
    args.push(format!("TMPDIR={}", text(&spec.tmp)?));
    args.push(program.to_owned());
    args.extend(program_args.iter().cloned());

    Ok(crate::Wrapped {
        program: sandbox_exec.to_path_buf(),
        args,
        files: vec![(file, profile(spec, checked)?)],
    })
}

/// The profile. A later rule wins over an earlier one: read rules, then write rules, then the
/// denials of the masked files.
fn profile(spec: &SandboxSpec, checked: &Checked<'_>) -> Result<String, SandboxError> {
    for mount in checked.read_only.iter().chain(&checked.read_write) {
        if mount.host != mount.guest {
            return Err(spec_error(format!(
                "macOS cannot show {} at {}: it has no mount namespace, a path is where the host \
                 has it",
                mount.host.display(),
                mount.guest.display()
            )));
        }
    }
    let read: Vec<&Path> = checked.read_only.iter().map(|mount| mount.host.as_path()).collect();
    let mut write: Vec<&Path> = vec![&spec.home, &spec.tmp];
    write.extend(checked.read_write.iter().map(|mount| mount.host.as_path()));

    let mut text = PREAMBLE.to_owned();
    for path in read {
        text.push_str(&format!("(allow file-read* (subpath {}))\n", quoted(path)?));
    }
    for path in write {
        text.push_str(&format!("(allow file-read* file-write* (subpath {}))\n", quoted(path)?));
    }
    for mask in &spec.masks {
        text.push_str(&format!("(deny file-read* file-write* (literal {}))\n", quoted(mask)?));
    }
    text.push_str(if spec.network { "(allow network*)\n" } else { "(deny network*)\n" });
    Ok(text)
}

/// A path as a string of the profile's language.
fn quoted(path: &Path) -> Result<String, SandboxError> {
    Ok(format!("\"{}\"", text(path)?.replace('\\', "\\\\").replace('"', "\\\"")))
}
