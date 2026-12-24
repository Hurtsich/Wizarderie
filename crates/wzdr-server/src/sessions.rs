//! The browser's sessions: two halves, together, stand for a token, and this server keeps the pair in
//! memory.
//!
//! A page signs in by trading a one-time code, or a token typed by hand, for a session
//! ([`super::routes::session`]). Its first half is a **cookie**: `HttpOnly` — no script reads it —,
//! `SameSite=Strict`, host-only. A browser hands that cookie to **every port of the host**, so to any
//! program that listens beside this one: alone it opens nothing. The second half, the **proof**, is
//! kept by the page in the storage of its own origin, which does hold the port, and sent in a header.
//! A script would have to steal the cookie, another server the proof: each is out of the other's reach.
//!
//! Like the tokens of the database, both are kept here hashed; nothing is written, and a restart
//! forgets every session, so the page asks to sign in again.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use sha2::{Digest, Sha256};
use tokio::sync::watch;
use wzdr_core::error::Error;

/// How many sessions wait at once: the oldest gives way, so that signing in in a loop fills nothing.
const OPEN: usize = 64;
/// Each half: 32 random bytes, in hex.
const SECRET_BYTES: usize = 32;

/// The two halves of a new session, given once and never kept here.
pub(crate) struct Halves {
    pub cookie: String,
    pub proof: String,
}

struct Session {
    token: String,
    /// The proof's digest; the cookie's is the key.
    proof: String,
    started: Instant,
    /// Told when the session ends: the streams it holds stop there.
    ends: watch::Sender<bool>,
}

/// The session a request came with: both halves were right.
#[derive(Clone)]
pub(crate) struct Resolved {
    pub token: String,
    /// Names the session to [`Sessions::end`].
    pub key: String,
    /// Told when the session ends.
    pub ends: watch::Receiver<bool>,
}

/// The sessions open on this server.
#[derive(Default)]
pub(crate) struct Sessions {
    open: Mutex<HashMap<String, Session>>,
}

impl Sessions {
    /// Opens a session for `token`.
    pub fn start(&self, token: String, now: Instant) -> Result<Halves, Error> {
        let halves = Halves { cookie: secret()?, proof: secret()? };
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        while open.len() >= OPEN {
            // Those of the same token first: an agent that signs in in a loop closes its own sessions,
            // never the user's.
            let first = open.iter().min_by_key(|(_, s)| (s.token != token, s.started));
            let Some(key) = first.map(|(key, _)| key.clone()) else { break };
            if let Some(session) = open.remove(&key) {
                let _ = session.ends.send(true);
            }
        }
        let (ends, _) = watch::channel(false);
        let proof = digest(&halves.proof);
        open.insert(digest(&halves.cookie), Session { token, proof, started: now, ends });
        Ok(halves)
    }

    /// The open session whose two halves these are; one without the other is no session.
    pub fn resolve(&self, cookie: &str, proof: &str) -> Option<Resolved> {
        let key = digest(cookie);
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let session = open.get(&key).filter(|s| s.proof == digest(proof))?;
        Some(Resolved { token: session.token.clone(), ends: session.ends.subscribe(), key })
    }

    /// Ends a session: every stream it holds stops.
    pub fn end(&self, key: &str) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = open.remove(key) {
            let _ = session.ends.send(true);
        }
    }
}

pub(crate) fn secret() -> Result<String, Error> {
    let mut bytes = [0u8; SECRET_BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|e| Error::Internal(format!("the system gives no random bytes: {e}")))?;
    Ok(hex(&bytes))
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
    fn a_session_resolves_to_its_token_with_both_halves_until_it_ends() {
        let sessions = Sessions::default();
        let now = Instant::now();
        let mine = sessions.start("secret-token".into(), now).unwrap();
        let other = sessions.start("secret-token".into(), now).unwrap();
        assert_eq!((mine.cookie.len(), mine.proof.len()), (SECRET_BYTES * 2, SECRET_BYTES * 2));
        assert_ne!(mine.cookie, mine.proof);
        let found = sessions.resolve(&mine.cookie, &mine.proof).unwrap();
        assert_eq!(found.token, "secret-token");
        assert!(!*found.ends.borrow());

        // One half, twice the same, the halves swapped, or those of two sessions: nothing.
        for (cookie, proof) in [
            (mine.cookie.as_str(), ""),
            ("", mine.proof.as_str()),
            (&mine.cookie, &mine.cookie),
            (&mine.proof, &mine.proof),
            (&mine.proof, &mine.cookie),
            (&mine.cookie, &other.proof),
        ] {
            assert!(sessions.resolve(cookie, proof).is_none(), "{cookie} {proof}");
        }

        sessions.end(&found.key);
        assert!(sessions.resolve(&mine.cookie, &mine.proof).is_none());
        assert!(*found.ends.borrow(), "the streams of the session are told");
        assert!(sessions.resolve(&other.cookie, &other.proof).is_some(), "the other goes on");
    }

    #[test]
    fn past_the_cap_the_oldest_session_gives_way_and_a_token_closes_its_own_first() {
        let sessions = Sessions::default();
        let start = Instant::now();
        let at = |i: usize| start + std::time::Duration::from_millis(i as u64);
        let opens = |halves: &Halves| sessions.resolve(&halves.cookie, &halves.proof).is_some();
        let user = sessions.start("user".into(), at(0)).unwrap();
        let agent = sessions.start("agent".into(), at(1)).unwrap();
        for i in 2..OPEN * 2 {
            sessions.start("agent".into(), at(i)).unwrap();
        }
        assert!(!opens(&agent), "the oldest of the token that asks gave way");
        assert!(opens(&user), "an agent that signs in in a loop does not sign the user out");

        for i in 0..OPEN {
            sessions.start(format!("token-{i}"), at(OPEN * 2 + i)).unwrap();
        }
        assert!(!opens(&user), "the oldest of all gave way");
        assert_eq!(sessions.open.lock().unwrap().len(), OPEN);
    }

    #[test]
    fn the_halves_are_kept_hashed() {
        let sessions = Sessions::default();
        let halves = sessions.start("token".into(), Instant::now()).unwrap();
        let open = sessions.open.lock().unwrap();
        assert!(!open.contains_key(&halves.cookie));
        assert_eq!(open[&digest(&halves.cookie)].proof, digest(&halves.proof));
    }
}
