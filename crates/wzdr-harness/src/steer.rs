//! The inbox of a run (plan §10.2): the file a session of a harness that is not read on its input
//! takes its messages from.
//!
//! The board appends one JSON line a message, `{"text": …}`. The session's side takes them all by
//! renaming the file and making an empty one at once, so that a line appended meanwhile lands in the
//! new file and is not lost: that is why the inbox is in a folder of its own (`steer`), which the
//! session's sandbox may write.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The inbox, under the run's folder.
pub const INBOX: &str = "steer/inbox";
/// The variable that names the inbox to the session, with or without a sandbox.
pub const INBOX_VAR: &str = "WZDR_INBOX";
/// What opens the messages a session is handed.
pub const HEADER: &str = "[From the board, while you work]";

/// Names the files a drain renames the inbox to: two drains of one process never meet.
static DRAINS: AtomicU64 = AtomicU64::new(0);

/// Appends `text` as one line, the file made (mode 0600) when it is absent.
///
/// The line is written under a lock on the file, and only to the file that is still the inbox once the
/// lock is held: a drain that renamed the file between the open and the write has the writer wait for
/// it, then start again on the new file. Without it that line goes into a file nobody reads.
pub fn append(inbox: &Path, text: &str) -> std::io::Result<()> {
    let line = serde_json::json!({ "text": text }).to_string();
    loop {
        let mut file = OpenOptions::new().create(true).append(true).mode(0o600).open(inbox)?;
        file.lock()?;
        let held = file.metadata()?.ino();
        // The path may name nothing (renamed, not made again yet) or another file: try again.
        if fs::metadata(inbox).is_ok_and(|now| now.ino() == held) {
            return writeln!(file, "{line}");
        }
    }
}

/// Takes every message, oldest first: the file is renamed, made empty again, read and removed. A file
/// that does not exist holds nothing.
pub fn drain(inbox: &Path) -> std::io::Result<Vec<String>> {
    let taken = taken_name(inbox);
    match fs::rename(inbox, &taken) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    }
    // Made before the read: a writer that comes in between finds the file, or makes it itself.
    OpenOptions::new().create(true).append(true).mode(0o600).open(inbox)?;
    // A writer that had the file open holds its lock: wait for its line, which is then in what is read.
    let content = File::open(&taken).and_then(|mut file| {
        file.lock()?;
        let mut content = Vec::new();
        file.read_to_end(&mut content).map(|_| content)
    });
    let _ = fs::remove_file(&taken);
    Ok(String::from_utf8_lossy(&content?)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| match serde_json::from_str::<serde_json::Value>(line) {
            Ok(value) => value["text"].as_str().unwrap_or(line).to_owned(),
            Err(_) => line.to_owned(),
        })
        .collect())
}

fn taken_name(inbox: &Path) -> PathBuf {
    let count = DRAINS.fetch_add(1, Ordering::Relaxed);
    let name = format!("taken-{}-{count}", std::process::id());
    inbox.parent().unwrap_or_else(|| Path::new(".")).join(name)
}

/// What a session is handed: the header, a line, the messages with a blank line between two. Nothing
/// for none.
pub fn block(messages: &[String]) -> String {
    if messages.is_empty() {
        return String::new();
    }
    format!("{HEADER}\n{}", messages.join("\n\n"))
}
