//! The browser's sessions: a cookie stands for a token, and this server keeps the pair in memory.
//!
//! A page signs in by trading a one-time code, or a token typed by hand, for a session cookie
//! ([`super::routes::session`]). The cookie is `HttpOnly` — no script reads it — `SameSite=Strict`,
//! and host-only: no `Domain` attribute, and its name carries the server's port, the one thing a
//! cookie can tie to an address (a cookie is shared by every port of a host). Like the tokens of
//! the database, the secret is kept here hashed; nothing is written, and a restart forgets every
//! session, so the page asks to sign in again.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use sha2::{Digest, Sha256};
use tokio::sync::watch;
use wzdr_core::error::Error;

/// How many sessions wait at once: the oldest gives way, so that signing in in a loop fills nothing.
const OPEN: usize = 64;
/// The cookie's value: 32 random bytes, in hex.
const SECRET_BYTES: usize = 32;

struct Session {
    token: String,
    started: Instant,
    /// Told when the session ends: the streams it holds stop there.
    ends: watch::Sender<bool>,
}

/// The sessions open on this server.
#[derive(Default)]
pub(crate) struct Sessions {
    open: Mutex<HashMap<String, Session>>,
}

impl Sessions {
    /// Opens a session for `token` and returns the secret the cookie is given (never kept here).
    pub fn start(&self, token: String, now: Instant) -> Result<String, Error> {
        let mut bytes = [0u8; SECRET_BYTES];
        getrandom::fill(&mut bytes)
            .map_err(|e| Error::Internal(format!("the system gives no random bytes: {e}")))?;
        let secret = hex(&bytes);
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        while open.len() >= OPEN {
            let oldest = open.iter().min_by_key(|(_, s)| s.started).map(|(k, _)| k.clone());
            let Some(oldest) = oldest else { break };
            if let Some(session) = open.remove(&oldest) {
                let _ = session.ends.send(true);
            }
        }
        let (ends, _) = watch::channel(false);
        open.insert(digest(&secret), Session { token, started: now, ends });
        Ok(secret)
    }

    /// The token behind `secret`, with the signal that closes the streams it holds, while it is open.
    pub fn resolve(&self, secret: &str) -> Option<(String, watch::Receiver<bool>)> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let session = open.get(&digest(secret))?;
        Some((session.token.clone(), session.ends.subscribe()))
    }

    /// Ends the session `secret` stands for: every stream it holds stops. `true` when it was open.
    pub fn end(&self, secret: &str) -> bool {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        match open.remove(&digest(secret)) {
            Some(session) => {
                let _ = session.ends.send(true);
                true
            }
            None => false,
        }
    }
}

fn digest(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_resolves_to_its_token_until_it_ends() {
        let sessions = Sessions::default();
        let now = Instant::now();
        let secret = sessions.start("secret-token".into(), now).unwrap();
        assert_eq!(secret.len(), SECRET_BYTES * 2);
        let (token, ends) = sessions.resolve(&secret).unwrap();
        assert_eq!(token, "secret-token");
        assert!(!*ends.borrow());
        assert!(sessions.resolve("another-secret").is_none());

        assert!(sessions.end(&secret));
        assert!(sessions.resolve(&secret).is_none());
        assert!(*ends.borrow(), "the streams of the session are told");
        assert!(!sessions.end(&secret), "a session ends once");
    }

    #[test]
    fn the_oldest_session_gives_way_past_the_cap() {
        let sessions = Sessions::default();
        let now = Instant::now();
        let first = sessions.start("first".into(), now).unwrap();
        for i in 1..=OPEN {
            sessions
                .start(format!("token-{i}"), now + std::time::Duration::from_millis(i as u64))
                .unwrap();
        }
        assert!(sessions.resolve(&first).is_none(), "the oldest gave way");
        assert_eq!(sessions.start("last".into(), now).unwrap().len(), SECRET_BYTES * 2);
    }

    #[test]
    fn the_secret_is_not_the_key_it_is_kept_under() {
        let sessions = Sessions::default();
        let secret = sessions.start("token".into(), Instant::now()).unwrap();
        let open = sessions.open.lock().unwrap();
        assert!(!open.contains_key(&secret), "the secret is kept hashed");
        assert!(open.contains_key(&digest(&secret)));
    }
}
