//! Message admission shared by the desktop and the benchmark. This boundary ends
//! before the async task is scheduled. It includes the actual lock and channel factories.
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub fn next_id() -> u64 {
    // Persisted task IDs also need to be unique after restarting the application.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    NEXT_ID.fetch_max(now, Ordering::Relaxed);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

pub fn admit<G, C>(
    input: &str,
    acquire: impl FnOnce() -> Result<G, String>,
    channel: impl FnOnce() -> C,
) -> Result<(u64, G, C), String> {
    if input.trim().is_empty() {
        return Err("Escribe un mensaje".into());
    }
    let guard = acquire()?;
    Ok((next_id(), guard, channel()))
}
