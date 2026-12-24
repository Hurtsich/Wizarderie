//! The only crate that opens the database (GC2, GC3).
//!
//! Every change is one transaction ([`Store::mutate`]): the rule of `wzdr_core::rules`, the write, the
//! event. The events are published to the subscribers once the transaction is committed. Reads go
//! through connections of their own, read-only, so that a slow one never holds the writer.

mod cards;
mod comments;
mod deliverables;
mod facts;
mod lead;
mod mentions;
mod migrate;
mod notes;
mod ops;
mod projects;
mod record;
mod repos;
mod requests;
mod roles;
mod runs;
mod settings;
mod specs;
mod tokens;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::types::Type;
use rusqlite::{Connection, OpenFlags, Row, TransactionBehavior};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use wzdr_core::error::Error;
use wzdr_core::model::{Event, Timestamp};

pub use cards::CardFilter;
pub use facts::{DispatchFacts, events_between_sql};
pub use lead::LeadState;
pub use migrate::{SCHEMA_VERSION, backup_file};
pub use ops::{EventFilter, PerformanceFacts};
pub use record::EVENT_KINDS;
pub use runs::{Claimed, RunEnding, runs_between_sql};
pub use tokens::one_time_code;

use record::Tx;

const BUSY: Duration = Duration::from_secs(5);

/// The board. Shared between threads: calls are synchronous.
pub struct Store {
    writer: Mutex<Connection>,
    /// `None`: in memory, where only the writer's connection sees the data.
    path: Option<PathBuf>,
    readers: Mutex<Vec<Connection>>,
    subscribers: Mutex<Vec<Sender<Event>>>,
}

impl Store {
    /// Opens the database, making and migrating it as needed (plan §6.4).
    pub fn open(path: &Path, backups: &Path, now: Timestamp) -> Result<Store, Error> {
        let conn = Connection::open(path).map_err(db)?;
        conn.busy_timeout(BUSY).map_err(db)?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(db)?;
        Store::ready(conn, Some(path.to_owned()), Some(backups), now)
    }

    pub fn open_in_memory(now: Timestamp) -> Result<Store, Error> {
        Store::ready(Connection::open_in_memory().map_err(db)?, None, None, now)
    }

    fn ready(
        mut conn: Connection,
        path: Option<PathBuf>,
        backups: Option<&Path>,
        now: Timestamp,
    ) -> Result<Store, Error> {
        conn.pragma_update(None, "foreign_keys", true).map_err(db)?;
        migrate::run(&mut conn, migrate::MIGRATIONS, backups, now)?;
        Ok(Store {
            writer: Mutex::new(conn),
            path,
            readers: Mutex::default(),
            subscribers: Mutex::default(),
        })
    }

    pub fn schema_version(&self) -> Result<u32, Error> {
        self.read(|conn| {
            conn.query_row("SELECT max(version) FROM schema_migrations", [], |row| row.get(0))
                .map_err(db)
        })
    }

    /// A consistent copy in the new file `to`.
    pub fn backup(&self, to: &Path) -> Result<(), Error> {
        migrate::snapshot(&lock(&self.writer), to)
    }

    /// Folds the write-ahead file into the database file and empties it, so that the one file `wzdr.db`
    /// holds the whole board. Called at a clean stop; a reader still open only makes it fold less.
    pub fn checkpoint(&self) -> Result<(), Error> {
        let conn = lock(&self.writer);
        conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).map_err(db)
    }

    /// Every event from now on, in order, each after its transaction commits.
    pub fn subscribe(&self) -> Receiver<Event> {
        let (sender, receiver) = channel();
        lock(&self.subscribers).push(sender);
        receiver
    }

    /// One mutation: `change` runs in a write transaction, rolled back when it fails.
    fn mutate<T>(&self, change: impl FnOnce(&mut Tx<'_>) -> Result<T, Error>) -> Result<T, Error> {
        let mut conn = lock(&self.writer);
        let transaction =
            conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        let mut tx = Tx { db: transaction, events: Vec::new() };
        let value = change(&mut tx)?;
        let Tx { db: transaction, events } = tx;
        transaction.commit().map_err(db)?;
        // Still under the writer's lock: the subscribers get the events in the journal's order.
        let mut subscribers = lock(&self.subscribers);
        for event in events {
            subscribers.retain(|subscriber| subscriber.send(event.clone()).is_ok());
        }
        Ok(value)
    }

    /// `query` sees one state of the database, whatever is written meanwhile.
    fn read<T>(&self, query: impl FnOnce(&Connection) -> Result<T, Error>) -> Result<T, Error> {
        let Some(path) = &self.path else {
            let conn = lock(&self.writer);
            return query(&conn);
        };
        let idle = lock(&self.readers).pop();
        let conn = match idle {
            Some(conn) => conn,
            None => {
                let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
                let conn = Connection::open_with_flags(path, flags).map_err(db)?;
                conn.busy_timeout(BUSY).map_err(db)?;
                conn
            }
        };
        let value = {
            let transaction = conn.unchecked_transaction().map_err(db)?;
            query(&transaction)
        };
        lock(&self.readers).push(conn);
        value
    }
}

/// A poisoned lock guards no broken state here: a transaction that panics is rolled back.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A unique index refusing a row is a conflict; anything else is a fault of ours.
fn db(error: rusqlite::Error) -> Error {
    use rusqlite::ffi::{SQLITE_CONSTRAINT_PRIMARYKEY, SQLITE_CONSTRAINT_UNIQUE};
    match &error {
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(
                failure.extended_code.get(),
                SQLITE_CONSTRAINT_UNIQUE | SQLITE_CONSTRAINT_PRIMARYKEY
            ) =>
        {
            Error::Conflict(format!("this already exists: {error}"))
        }
        _ => Error::Internal(format!("the database refused: {error}")),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The text of an enumeration, spelled as its serde form (plan §6.1).
fn word<T: Serialize>(value: &T) -> Result<String, Error> {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(word)) => Ok(word),
        _ => Err(Error::Internal("a value that is not a word".into())),
    }
}

/// The text of a value as JSON, for a column that holds one.
pub(crate) fn json<T: Serialize>(value: &T) -> Result<String, Error> {
    serde_json::to_string(value).map_err(|e| Error::Internal(format!("not serializable: {e}")))
}

fn unreadable(index: usize, error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(error))
}

/// A column holding the word of an enumeration, or NULL.
fn column_word<T: DeserializeOwned>(row: &Row<'_>, name: &str) -> rusqlite::Result<Option<T>> {
    let index = row.as_ref().column_index(name)?;
    row.get::<_, Option<String>>(index)?
        .map(|word| serde_json::from_value(word.into()).map_err(|e| unreadable(index, e)))
        .transpose()
}

/// The same, for a column that is never NULL.
fn column_required<T: DeserializeOwned>(row: &Row<'_>, name: &str) -> rusqlite::Result<T> {
    column_word(row, name)?
        .ok_or_else(|| rusqlite::Error::InvalidColumnType(0, name.to_owned(), Type::Null))
}

/// A column holding JSON, or NULL.
pub(crate) fn column_json<T: DeserializeOwned>(
    row: &Row<'_>,
    name: &str,
) -> rusqlite::Result<Option<T>> {
    let index = row.as_ref().column_index(name)?;
    row.get::<_, Option<String>>(index)?
        .map(|text| serde_json::from_str(&text).map_err(|e| unreadable(index, e)))
        .transpose()
}
