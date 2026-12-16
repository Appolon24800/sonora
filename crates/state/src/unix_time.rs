//! Wall-clock timestamps for stored records and external services.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn elapsed() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

pub(crate) fn seconds() -> u64 {
    elapsed().as_secs()
}

/// SQLite stores timestamps as signed integers.
pub(crate) fn seconds_i64() -> i64 {
    seconds() as i64
}

/// History and playlist pages distinguish writes within the same second.
pub(crate) fn milliseconds() -> i64 {
    elapsed().as_millis().min(i64::MAX as u128) as i64
}

/// A snapshot expires exactly at its lifetime. A clock adjustment can put it in the future.
pub(crate) fn fresh(saved: u64, lifetime: Duration) -> bool {
    seconds().saturating_sub(saved) < lifetime.as_secs()
}
