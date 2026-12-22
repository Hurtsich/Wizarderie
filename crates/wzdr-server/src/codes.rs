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
