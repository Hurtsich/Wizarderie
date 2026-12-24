//! The one-time codes that hand a browser page its token without writing the token in an address.
//!
//! A code stands for the token of whoever asked for it. It lives in this server's memory only, for
//! [`TTL`], and the first exchange takes it away: a code read in a browser's history or in a process
//! list after that is worth nothing.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a code may be exchanged.
pub(crate) const TTL: Duration = Duration::from_secs(120);
/// How many codes wait at once: the oldest gives way, so that asking in a loop fills nothing.
const PENDING: usize = 8;

struct Pending {
    token: String,
    expires: Instant,
}

#[derive(Default)]
pub(crate) struct Codes {
    pending: Mutex<HashMap<String, Pending>>,
}

impl Codes {
    pub fn add(&self, code: String, token: String, now: Instant) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        pending.retain(|_, p| p.expires > now);
        while pending.len() >= PENDING {
            let oldest = pending.iter().min_by_key(|(_, p)| p.expires).map(|(c, _)| c.clone());
            let Some(oldest) = oldest else { break };
            pending.remove(&oldest);
        }
        pending.insert(code, Pending { token, expires: now + TTL });
    }

    /// The token behind `typed`, once: case, spaces and dashes are the reader's, not the code's.
    pub fn take(&self, typed: &str, now: Instant) -> Option<String> {
        let code: String = typed
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let found = pending.remove(&code)?;
        (found.expires > now).then_some(found.token)
    }
}

/// How long a ticket may open its file: the time for a tab to ask for it.
pub(crate) const TICKET_TTL: Duration = Duration::from_secs(60);
/// How many tickets wait at once: the oldest gives way.
const TICKETS: usize = 32;

struct Ticket {
    token: String,
    deliverable: i64,
    expires: Instant,
}

/// The one-use tickets that open a delivered file in a tab of its own. A navigation sends no header,
/// and the session's cookie alone opens nothing: the address carries a ticket, good once, for one
/// file, which stands for the token of whoever asked for it (`docs/security.md`).
#[derive(Default)]
pub(crate) struct Tickets {
    pending: Mutex<HashMap<String, Ticket>>,
}

impl Tickets {
    pub fn add(&self, ticket: String, token: String, deliverable: i64, now: Instant) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        pending.retain(|_, t| t.expires > now);
        while pending.len() >= TICKETS {
            let oldest = pending.iter().min_by_key(|(_, t)| t.expires).map(|(k, _)| k.clone());
            let Some(oldest) = oldest else { break };
            pending.remove(&oldest);
        }
        pending.insert(ticket, Ticket { token, deliverable, expires: now + TICKET_TTL });
    }

    /// The token behind a ticket for this file, once. Shown for another file, it is spent too.
    pub fn take(&self, ticket: &str, deliverable: i64, now: Instant) -> Option<String> {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let found = pending.remove(ticket)?;
        (found.deliverable == deliverable && found.expires > now).then_some(found.token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_taken_once_whatever_the_way_it_is_typed() {
        let codes = Codes::default();
        let now = Instant::now();
        codes.add("ABCDE12345".into(), "secret".into(), now);
        assert_eq!(codes.take("abcde-12345 ", now).as_deref(), Some("secret"));
        assert_eq!(codes.take("ABCDE12345", now), None);
    }

    #[test]
    fn a_code_expires() {
        let codes = Codes::default();
        let now = Instant::now();
        codes.add("A".into(), "secret".into(), now);
        assert_eq!(codes.take("A", now + TTL), None);
        codes.add("B".into(), "secret".into(), now);
        assert_eq!(
            codes.take("B", now + TTL - Duration::from_millis(1)).as_deref(),
            Some("secret")
        );
    }

    #[test]
    fn a_ticket_opens_its_own_file_once_and_in_time() {
        let tickets = Tickets::default();
        let now = Instant::now();
        let add = |name: &str| tickets.add(name.into(), "secret".into(), 3, now);
        add("a");
        assert_eq!(tickets.take("a", 3, now).as_deref(), Some("secret"));
        assert_eq!(tickets.take("a", 3, now), None, "good once");
        add("b");
        assert_eq!(tickets.take("b", 4, now), None, "another file");
        assert_eq!(tickets.take("b", 3, now), None, "and spent");
        add("c");
        assert_eq!(tickets.take("c", 3, now + TICKET_TTL), None, "too late");
    }

    #[test]
    fn the_oldest_code_gives_way_past_the_cap() {
        let codes = Codes::default();
        let now = Instant::now();
        for i in 0..=PENDING {
            codes.add(format!("C{i}"), "secret".into(), now + Duration::from_millis(i as u64));
        }
        assert_eq!(codes.take("C0", now), None);
        assert!(codes.take("C1", now).is_some());
    }
}
