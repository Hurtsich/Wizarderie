//! The tokens (plan §13.1): 32 random bytes in hex, of which the database keeps the SHA-256 only.

use rusqlite::{Connection, OptionalExtension, params};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, RunId, Timestamp};

use crate::{Store, column_required, db, hex, sha256_hex};

const BYTES: usize = 32;

/// The letters of a one-time code: Crockford's base 32, without the ones a reader confuses.
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_CHARS: usize = 10;

/// A short secret a person may type, of 50 random bits: good for one use and a short time only,
/// which is the caller's to hold (the server keeps it in memory, never here).
pub fn one_time_code() -> Result<String, Error> {
    let mut bytes = [0u8; CODE_CHARS];
    getrandom::fill(&mut bytes)
        .map_err(|e| Error::Internal(format!("the system gives no random bytes: {e}")))?;
    Ok(bytes.iter().map(|b| CODE_ALPHABET[usize::from(b % 32)] as char).collect())
}

/// A new token of `kind`, stored hashed and returned in clear this once.
pub(crate) fn issue(
    conn: &Connection,
    kind: &str,
    run: Option<RunId>,
    now: Timestamp,
) -> Result<String, Error> {
    let mut bytes = [0u8; BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|e| Error::Internal(format!("the system gives no random bytes: {e}")))?;
    let token = hex(&bytes);
    conn.execute(
        "INSERT INTO tokens (hash, kind, run_id, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![sha256_hex(token.as_bytes()), kind, run, now],
    )
    .map_err(db)?;
    Ok(token)
}

pub(crate) fn revoke_run(conn: &Connection, run: RunId, now: Timestamp) -> Result<(), Error> {
    conn.execute(
        "UPDATE tokens SET revoked_at = ?2 WHERE run_id = ?1 AND revoked_at IS NULL",
        params![run, now],
    )
    .map_err(db)?;
    Ok(())
}

impl Store {
    /// The user's and the lead's tokens, in that order, when this call is the one that made them.
    pub fn ensure_tokens(&self, now: Timestamp) -> Result<Option<(String, String)>, Error> {
        self.mutate(|tx| {
            let made: bool = tx
                .db
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM tokens WHERE kind IN ('user', 'lead'))",
                    [],
                    |row| row.get(0),
                )
                .map_err(db)?;
            if made {
                return Ok(None);
            }
            let user = issue(&tx.db, "user", None, now)?;
            let lead = issue(&tx.db, "lead", None, now)?;
            Ok(Some((user, lead)))
        })
    }

    /// Who holds `token`; `None` when it is unknown or revoked.
    pub fn actor_for(&self, token: &str) -> Result<Option<Actor>, Error> {
        let hash = sha256_hex(token.as_bytes());
        self.read(|conn| {
            let found: Option<(String, Option<RunId>)> = conn
                .query_row(
                    "SELECT kind, run_id FROM tokens WHERE hash = ?1 AND revoked_at IS NULL",
                    [&hash],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(db)?;
            let Some((kind, run)) = found else { return Ok(None) };
            match (kind.as_str(), run) {
                ("user", _) => Ok(Some(Actor::Human)),
                ("lead", _) => Ok(Some(Actor::Lead)),
                ("run", Some(run)) => conn
                    .query_row(
                        "SELECT role, instance, card_id, kind, harness FROM runs WHERE id = ?1",
                        [run],
                        |row| {
                            Ok(Actor::Agent {
                                role: row.get(0)?,
                                instance: row.get(1)?,
                                run,
                                card: row.get(2)?,
                                kind: column_required(row, "kind")?,
                                harness: row.get(4)?,
                            })
                        },
                    )
                    .map(Some)
                    .map_err(db),
                _ => Err(Error::Internal("a token of no known kind".into())),
            }
        })
    }
}
