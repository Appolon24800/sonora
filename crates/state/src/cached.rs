//! JSON snapshots in cache.sqlite. Call these on a blocking worker.

use serde::Serialize;
use serde::de::DeserializeOwned;
use storage::Cache;

/// Treats an unreadable or outdated payload as a cache miss so the provider can replace it.
pub(crate) fn read<T: DeserializeOwned>(cache: &Cache, key: &str) -> Option<T> {
    cache
        .read(key, |text| serde_json::from_str(text))
        .inspect_err(|error| log::warn!("cache: cannot read a snapshot: {error:#}"))
        .ok()??
        .inspect_err(|error| log::debug!("cache: cannot decode a snapshot: {error}"))
        .ok()
}

/// Replaces the snapshot unconditionally. Concurrent loads that can finish out of order
/// use `Cache::write_newer` with their start time instead.
pub(crate) fn write(
    cache: &Cache,
    key: &str,
    value: &impl Serialize,
    saved: u64,
) -> anyhow::Result<()> {
    cache.write(key, &serde_json::to_string(value)?, saved as i64)
}
