//! The server's clock (plan §6.1).

use std::time::{SystemTime, UNIX_EPOCH};

use wzdr_core::model::Timestamp;

/// Current Unix timestamp in milliseconds, UTC.
pub fn now() -> Timestamp {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
