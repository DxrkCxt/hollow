// SPDX-License-Identifier: GPL-3.0-only

//! Unix epoch milliseconds used by keep-alive, visibility throttle, and HMAC.

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
