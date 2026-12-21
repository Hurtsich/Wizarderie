//! `wzdr backup` and `wzdr restore`: a copy of the board made by hand, and the way back to one (plan of
//! I4, §12.5).
//!
//! Neither opens the database as the server does: that would migrate it. A copy is made through a
//! read-only connection (`wzdr_store::backup_file`), so that what a server killed in the middle left in
//! the write-ahead file is in it.

use crate::text::{pick, tr};
use std::fs::{self, File, OpenOptions};
use std::io::Read as _;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;
use serde_json::json;
use wzdr_core::model::Timestamp;

use super::Context;
use crate::client::CliError;
use crate::serve;

const DATABASE: &str = "wzdr.db";
/// The two files SQLite keeps beside a database in use.
const BESIDE: [&str; 2] = ["-wal", "-shm"];
/// How a file that is an SQLite database starts.
const MAGIC: &[u8; 16] = b"SQLite format 3\0";
/// The header of a database file, in bytes.
const HEADER: usize = 100;

#[derive(Args)]
pub struct RestoreArgs {
    /// The file to put in the board's place: one of `<home>/backups`
    file: PathBuf,
}

fn now() -> Timestamp {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    Timestamp::try_from(since.as_millis()).unwrap_or(Timestamp::MAX)
}

fn io(what: &str, path: &Path, error: &std::io::Error) -> CliError {
    CliError::refused(tr!(
        "cannot {what} {}: {error}",
        "impossible de {what} {} : {error}",
        path.display()
    ))
}

/// `path` with `suffix` after its name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The folder of the backups, made when it is not there.
fn backups(home: &Path) -> Result<PathBuf, CliError> {
    let folder = home.join("backups");
    fs::create_dir_all(&folder).map_err(|e| io(pick("create", "créer"), &folder, &e))?;
    Ok(folder)
}

/// The home's lock, as `wzdr serve` takes it: a server is alive exactly while it is held. `None`:
/// one holds it.
fn lock(home: &Path) -> Result<Option<File>, CliError> {
    let path = home.join("serve.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| io(pick("open", "ouvrir"), &path, &e))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(io(pick("lock", "verrouiller"), &path, &e)),
    }
}

fn no_board(home: &Path) -> CliError {
    CliError::refused(tr!(
        "there is no board in {}: the server makes one at its first start",
        "il n'y a pas de tableau dans {} : le serveur en crée un à son premier démarrage",
        home.display()
    ))
}

/// `wzdr backup`: whether a server runs or not.
pub fn backup(context: &Context) -> Result<(), CliError> {
    let home = serve::home();
    let database = home.join(DATABASE);
    if !database.is_file() {
        return Err(no_board(&home));
    }
    let to = backups(&home)?.join(format!("wzdr-manual-{}.db", now()));
    wzdr_store::backup_file(&database, &to).map_err(serve::failed)?;
    let path = to.display().to_string();
    context.out.show(&json!({"path": path}), &|_| path.clone());
    Ok(())
}

/// Whether `file` is an SQLite database that holds at least a page: it starts as one does, and is as
/// long as the page its header names. SQLite itself reads a shorter file — an empty one, a truncated
/// one — as an empty database, and the next start would make a new board of it.
fn is_database(file: &Path) -> Result<bool, CliError> {
    let mut start = [0u8; HEADER];
    let mut held = File::open(file).map_err(|e| io(pick("read", "lire"), file, &e))?;
    match held.read_exact(&mut start) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
        Err(e) => return Err(io(pick("read", "lire"), file, &e)),
    }
    // Bytes 16 and 17: the page's size, where 1 stands for 65 536.
    let page = match u64::from(u16::from_be_bytes([start[16], start[17]])) {
        1 => 65_536,
        size => size,
    };
    let length = held.metadata().map_err(|e| io(pick("read", "lire"), file, &e))?.len();
    Ok(start[..MAGIC.len()] == *MAGIC && page >= 512 && length >= page)
}

/// The database of the home, kept in `to` before it is replaced. A copy made as a backup is, never the
/// file moved: what is only in the write-ahead file would be lost. `false`: the database could not be
/// read, and its files were copied as they are.
fn keep(database: &Path, to: &Path) -> Result<bool, CliError> {
    if wzdr_store::backup_file(database, to).is_ok() {
        return Ok(true);
    }
    // A database nobody can read is the one a restore is most needed on: it is not refused.
    let _ = fs::remove_file(to);
    fs::copy(database, to).map_err(|e| io(pick("copy", "copier"), database, &e))?;
    for suffix in BESIDE {
        let file = beside(database, suffix);
        if file.is_file() {
            fs::copy(&file, beside(to, suffix))
                .map_err(|e| io(pick("copy", "copier"), &file, &e))?;
        }
    }
    Ok(false)
}

/// `wzdr restore <file>`: the board becomes the one of `file`; the one it replaces is kept.
pub fn restore(context: &Context, args: &RestoreArgs) -> Result<(), CliError> {
    let home = serve::home();
    if !home.is_dir() {
        return Err(no_board(&home));
    }
    let database = home.join(DATABASE);
    let Some(held) = lock(&home)? else {
        return Err(CliError::refused(match serve::server_info() {
            Some(info) => tr!(
                "a server is running (pid {}, port {}): stop it with `wzdr stop`, then restore",
                "un serveur tourne (pid {}, port {}) : arrêtez-le avec `wzdr stop`, puis restaurez",
                info.pid,
                info.port
            ),
            None => tr!(
                "a server is starting on this home: stop it with `wzdr stop`, then restore",
                "un serveur démarre sur ce dossier : arrêtez-le avec `wzdr stop`, puis restaurez"
            ),
        }));
    };
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if same(&args.file, &database) {
        return Err(CliError::refused(tr!(
            "this file is the board's own database: name a backup",
            "ce fichier est la base du tableau lui-même : nommez une sauvegarde"
        )));
    }
    if !is_database(&args.file)? {
        return Err(CliError::refused(tr!(
            "{} is not a database: name a file of {}",
            "{} n'est pas une base de données : nommez un fichier de {}",
            args.file.display(),
            home.join("backups").display()
        )));
    }
    // The file is read whole before anything of the home changes: one that cannot be is refused here.
    let staged = beside(&database, ".restore");
    let _ = fs::remove_file(&staged);
    wzdr_store::backup_file(&args.file, &staged).map_err(serve::failed)?;

    let mut kept = None;
    if database.is_file() {
        let to = backups(&home)?.join(format!("wzdr-before-restore-{}.db", now()));
        let whole = keep(&database, &to).inspect_err(|_| {
            let _ = fs::remove_file(&staged);
        })?;
        kept = Some((to, whole));
    }
    // The write-ahead file first: left beside another database, it would be played into it.
    for suffix in BESIDE {
        let file = beside(&database, suffix);
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io(pick("remove", "supprimer"), &file, &e)),
        }
    }
    fs::rename(&staged, &database).map_err(|e| io(pick("write", "écrire"), &database, &e))?;
    drop(held);

    let restored = args.file.display().to_string();
    let document = json!({
        "restored": restored,
        "kept": kept.as_ref().map(|(path, _)| path.display().to_string()),
        "kept_readable": kept.as_ref().map(|(_, whole)| *whole),
    });
    context.out.show(&document, &|_| {
        let mut lines =
            vec![tr!("The board is the one of {restored}.", "Le tableau est celui de {restored}.")];
        match &kept {
            Some((path, true)) => {
                lines.push(tr!(
                    "The one it replaced is kept: {}",
                    "Celui qu'il a remplacé est gardé : {}",
                    path.display()
                ));
            }
            Some((path, false)) => lines.push(tr!(
                "The one it replaced could not be read; its files are kept as they were: {}",
                "Celui qu'il a remplacé était illisible ; ses fichiers sont gardés tels quels : {}",
                path.display()
            )),
            None => {}
        }
        lines.push(tr!(
            "Start the server: wzdr serve --detach",
            "Démarrez le serveur : wzdr serve --detach"
        ));
        lines.join("\n")
    });
    Ok(())
}
