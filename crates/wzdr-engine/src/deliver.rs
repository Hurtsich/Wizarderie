//! Deliverables' files (plan §14): the server copies a card's file into `deliverables/`, keeps the one
//! it replaces under `versions/`, and writes each element's read-me from the record.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use time::OffsetDateTime;
use wzdr_core::error::Error;
use wzdr_core::model::{Card, CardId, Event, Project, Timestamp};
use wzdr_core::ports::{DeliverRequest, Deliverable};
use wzdr_core::rules::check_deliver;

use crate::ctx::{Ctx, create_dir, lock};

const README: &str = "README.md";
const VERSIONS: &str = "versions";

/// Held while an element's files, rows or read-me change: they are always the same set.
static ELEMENTS: Mutex<()> = Mutex::new(());

pub fn deliver(ctx: &Ctx, request: &DeliverRequest) -> Result<Deliverable, Error> {
    let card = ctx.store.card(request.card)?;
    // Before anything is touched: a refusal leaves no trace.
    check_deliver(&request.by, &card)?;
    check_part("domain", &request.domain)?;
    check_part("element", &request.element)?;
    let project = ctx.project(card.project_id)?;
    let name = file_name(&request.source)?;
    let (mut source, mode) = open_source(ctx, &project, &card, &request.source)?;

    let _held = lock(&ELEMENTS);
    // Two names that differ by their case only are one file on macOS.
    let clash =
        ctx.store.element(&project.slug, &request.domain, &request.element)?.into_iter().find(
            |row| {
                row.replaced_at.is_none()
                    && row.file != name
                    && row.file.to_lowercase() == name.to_lowercase()
            },
        );
    if let Some(row) = clash {
        return Err(Error::Invalid(format!(
            "the element already holds `{}`: deliver under that name, or another one",
            row.file
        )));
    }

    let root = ctx.project_dir(&project.slug).join("deliverables");
    let domain = root.join(&request.domain);
    let dir = domain.join(&request.element);
    create_dir(&dir)?;
    let delivered = place(ctx, request, &dir, &name, &mut source, mode);
    if delivered.is_err() {
        // Only the folders this delivery leaves empty go; `deliverables/` itself is mounted.
        for folder in [&dir, &domain] {
            let _ = fs::remove_dir(folder);
        }
    }
    let delivered = delivered?;
    // The delivery is recorded: a read-me that cannot be written does not undo it.
    if let Err(error) = write_readme(ctx, &project, &request.domain, &request.element) {
        tracing::warn!(card = card.id, "the read-me is not rewritten: {error}");
    }
    Ok(delivered)
}

/// Copy beside, keep the file of the same name, rename into place, record. A failure leaves the
/// element's folder as it was.
fn place(
    ctx: &Ctx,
    request: &DeliverRequest,
    dir: &Path,
    name: &str,
    source: &mut File,
    mode: u32,
) -> Result<Deliverable, Error> {
    static COPIES: AtomicU64 = AtomicU64::new(0);
    let copy = COPIES.fetch_add(1, Ordering::Relaxed);
    // A delivered name never starts with `.`: this one is nobody's.
    let temporary = dir.join(format!(".incoming-{}-{copy}", std::process::id()));
    let now = ctx.now();
    let target = dir.join(name);
    let kept = copy_into(source, &temporary, mode).and_then(|()| keep_version(dir, name, now));
    let kept = match kept {
        Ok(kept) => kept,
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
    };
    let recorded = fs::rename(&temporary, &target)
        .map_err(|e| failed("put the file in place", &target, &e))
        .and_then(|()| ctx.store.record_delivery(request, name, now));
    match recorded {
        Ok((delivered, _)) => Ok(delivered),
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            let undone = match &kept {
                Some(version) => fs::rename(version, &target),
                None => fs::remove_file(&target).or_else(|e| match e.kind() {
                    io::ErrorKind::NotFound => Ok(()),
                    _ => Err(e),
                }),
            };
            if let Err(undo) = undone {
                tracing::error!("{} is not as it was: {undo}", target.display());
            }
            if let Some(folder) = kept.as_deref().and_then(Path::parent) {
                let _ = fs::remove_dir(folder);
                let _ = fs::remove_dir(dir.join(VERSIONS));
            }
            Err(error)
        }
    }
}

fn failed(what: &str, path: &Path, error: &io::Error) -> Error {
    Error::Internal(format!("cannot {what} {}: {error}", path.display()))
}

fn copy_into(source: &mut File, to: &Path, mode: u32) -> Result<(), Error> {
    let written = OpenOptions::new().write(true).create_new(true).mode(0o600).open(to).and_then(
        |mut file| {
            io::copy(source, &mut file)?;
            // The source's own permissions, and always readable by its owner.
            file.set_permissions(fs::Permissions::from_mode((mode & 0o777) | 0o400))
        },
    );
    written.map_err(|e| failed("copy to", to, &e))
}

/// Moves the element's current file of this name, if it holds one, to the first of
/// `versions/<date>`, `<date>-2`… that holds none of that name. Returns where it went.
fn keep_version(dir: &Path, name: &str, now: Timestamp) -> Result<Option<PathBuf>, Error> {
    let current = dir.join(name);
    if fs::symlink_metadata(&current).is_err() {
        return Ok(None);
    }
    let date = date(now);
    let versions = dir.join(VERSIONS);
    let mut folder = versions.join(&date);
    let mut n = 1;
    while fs::symlink_metadata(folder.join(name)).is_ok() {
        n += 1;
        folder = versions.join(format!("{date}-{n}"));
    }
    create_dir(&folder)?;
    let kept = folder.join(name);
    fs::rename(&current, &kept).map_err(|e| failed("keep the version of", &current, &e))?;
    Ok(Some(kept))
}

/// The day of an instant, in UTC.
fn date(at: Timestamp) -> String {
    let day = OffsetDateTime::from_unix_timestamp(at.div_euclid(1000))
        .unwrap_or(OffsetDateTime::UNIX_EPOCH);
    format!("{:04}-{:02}-{:02}", day.year(), u8::from(day.month()), day.day())
}

fn check_part(what: &str, name: &str) -> Result<(), Error> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || !name.chars().all(allowed) {
        return Err(Error::Invalid(format!(
            "`{name}` is not a deliverable's {what}: use a-z, 0-9 and `-`"
        )));
    }
    Ok(())
}

/// The name the file is delivered under: the one it was given by, a link's included.
fn file_name(source: &str) -> Result<String, Error> {
    let name = Path::new(source).file_name().and_then(|name| name.to_str()).ok_or_else(|| {
        Error::Invalid(format!("`{source}` names no file: give the path of one file"))
    })?;
    let reserved = [README, VERSIONS].iter().any(|taken| name.eq_ignore_ascii_case(taken));
    if reserved || name.starts_with('.') || name.chars().any(char::is_control) {
        return Err(Error::Invalid(format!(
            "`{name}` cannot be delivered under that name: rename the file (`{README}`, \
             `{VERSIONS}` and hidden names are the folder's own)"
        )));
    }
    Ok(name.to_owned())
}

/// Opens the file to deliver, once it is known to be in the card's `work/` folder or its worktree.
/// The agent writes in both: what is checked is the file that was opened, not the path that was given.
fn open_source(
    ctx: &Ctx,
    project: &Project,
    card: &Card,
    source: &str,
) -> Result<(File, u32), Error> {
    let work = ctx.work_dir(project, card)?;
    let worktree = ctx.repo(project)?.workspace(card.id, &ctx.objects_root()).path;
    let roots: Vec<PathBuf> =
        [&work, &worktree].iter().filter_map(|root| fs::canonicalize(root).ok()).collect();
    let outside = || {
        Error::Invalid(format!(
            "`{source}` is not a file of card {}: it must be under {} or {}",
            card.id,
            work.display(),
            worktree.display()
        ))
    };
    let inside = |path: &Path| roots.iter().any(|root| path.starts_with(root));

    let path = Path::new(source);
    if !path.is_absolute() {
        return Err(Error::Invalid(format!("`{source}` is not a full path: give one")));
    }
    let real = fs::canonicalize(path).map_err(|_| outside())?;
    if !inside(&real) {
        return Err(outside());
    }
    // Not a link put there since, and no wait on a pipe.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&real)
        .map_err(|_| outside())?;
    let metadata = file.metadata().map_err(|e| failed("read", &real, &e))?;
    if !metadata.is_file() {
        return Err(Error::Invalid(format!(
            "`{source}` is not a file: deliver one file at a time"
        )));
    }
    if !opened_path(&file, &real).is_some_and(|opened| inside(&opened)) {
        return Err(outside());
    }
    Ok((file, metadata.permissions().mode()))
}

/// Where the open file is: asked of the kernel, so that a folder swapped for a link is seen.
#[cfg(target_os = "linux")]
fn opened_path(file: &File, _asked: &Path) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
}

/// Without `/proc`: the path still resolves to itself and to the file that was opened.
#[cfg(not(target_os = "linux"))]
fn opened_path(file: &File, asked: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let (there, here) = (fs::symlink_metadata(asked).ok()?, file.metadata().ok()?);
    let same = (there.dev(), there.ino()) == (here.dev(), here.ino());
    (same && fs::canonicalize(asked).ok()? == asked).then(|| asked.to_owned())
}

/// Rewrites an element's read-me from its rows and their cards.
fn write_readme(ctx: &Ctx, project: &Project, domain: &str, element: &str) -> Result<(), Error> {
    let rows = ctx.store.element(&project.slug, domain, element)?;
    let mut cards = Vec::new();
    for row in rows.iter().filter(|row| row.replaced_at.is_none()) {
        if !cards.iter().any(|card: &Card| card.id == row.card_id) {
            cards.push(ctx.store.card(row.card_id)?);
        }
    }
    let dir = ctx.project_dir(&project.slug).join("deliverables").join(domain).join(element);
    let temporary = dir.join(".readme");
    fs::write(&temporary, readme(&rows, &cards))
        .and_then(|()| fs::rename(&temporary, dir.join(README)))
        .map_err(|e| failed("write the read-me of", &dir, &e))
}

/// The read-me of an element: one line for each current file.
pub fn readme(element: &[Deliverable], cards: &[Card]) -> String {
    let Some(first) = element.first() else { return String::new() };
    let mut text = format!(
        "# {}/{}\n\nWritten by the board from its record: do not edit.\n\n",
        first.domain, first.element
    );
    let mut current: Vec<&Deliverable> =
        element.iter().filter(|row| row.replaced_at.is_none()).collect();
    current.sort_by(|a, b| a.file.cmp(&b.file));
    for row in current {
        // One line whatever was typed.
        let what = row.what.as_deref().unwrap_or_default();
        let mut what = what.split_whitespace().collect::<Vec<_>>().join(" ");
        if !what.is_empty() {
            what = format!("{what} · ");
        }
        let card = cards.iter().find(|card| card.id == row.card_id);
        let validated = match card.and_then(|c| Some((c.validated_by.as_ref()?, c.validated_at?))) {
            Some((by, at)) => format!("yes ({by}, {})", date(at)),
            None => "no".to_owned(),
        };
        text.push_str(&format!(
            "- `{}` — {what}delivered on {} from card #{} · validated: {validated}\n",
            row.file,
            date(row.delivered_at),
            row.card_id
        ));
    }
    text
}

/// Rewrites the read-me of every element where a file of the card is current.
fn rewrite_for(ctx: &Ctx, card: CardId) -> Result<(), Error> {
    let project = ctx.project(ctx.store.card(card)?.project_id)?;
    let _held = lock(&ELEMENTS);
    let mut elements: Vec<(String, String)> = ctx
        .store
        .deliverables(&project.slug, true)?
        .into_iter()
        .filter(|row| row.card_id == card)
        .map(|row| (row.domain, row.element))
        .collect();
    elements.dedup();
    for (domain, element) in elements {
        write_readme(ctx, &project, &domain, &element)?;
    }
    Ok(())
}

/// Called by the dispatcher's loop for every event of the journal.
pub fn on_event(ctx: &Ctx, event: &Event) {
    // Whatever gives a card its validation, or takes it back.
    let validation =
        matches!(event.kind.as_str(), "card.validated" | "card.reopened" | "card.returned");
    if let Some(card) = event.card_id.filter(|_| validation)
        && let Err(error) = rewrite_for(ctx, card)
    {
        tracing::warn!(card, "the read-mes are not rewritten: {error}");
    }
}
