// SPDX-License-Identifier: GPL-3.0-only

//! Time helpers: Unix epoch milliseconds for HMAC and monotonic milliseconds for RTT.

use std::sync::OnceLock;
use std::time::Instant;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Strictly monotonic millisecond clock starting at `1` (never `0`), immune to wall-clock jumps.
pub fn monotonic_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    start.elapsed().as_millis() as i64 + 1
}
