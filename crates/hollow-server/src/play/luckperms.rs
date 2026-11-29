// SPDX-License-Identifier: GPL-3.0-only

//! LuckPerms prefix / suffix / group / weight and custom placeholders.
//!
//! Only HMAC-signed plugin messages from the proxy are accepted — a client on
//! the same channel cannot spoof rank or sort order.
//!
//! LuckPerms (`luckperms.channel`, default `hollow:luckperms`):
//!
//! ```text
//! v1 \0 uuid \0 prefix \0 suffix \0 group \0 unix_ms \0 hex
//! v2 \0 uuid \0 prefix \0 suffix \0 group \0 weight \0 unix_ms \0 hex
//! ```
//!
//! Custom placeholders (`luckperms.placeholdersChannel`, also via BungeeCord
//! `Forward` / `ForwardToPlayer` on `BungeeCord` / `bungeecord:main`):
//!
//! ```text
//! v1 \0 uuid \0 unix_ms \0 key \0 value \0 key \0 value \0 hex
//! ```
//!
//! HMAC-SHA256(secret, body through the last field's trailing NUL).

use std::sync::Arc;

use hmac::{Hmac, KeyInit, Mac};
use hollow_data::LuckPermsSettings;
use hollow_protocol::registry::State;
use sha2::Sha256;
use uuid::Uuid;

use crate::connection::ClientConnection;
use crate::server::log;

pub use hollow_data::LuckPermsSettings as LuckPerms;

type HmacSha256 = Hmac<Sha256>;

const MAX_PREFIX: usize = 128;
const MAX_SUFFIX: usize = 128;
const MAX_GROUP: usize = 36;
const MAX_PLACEHOLDER_KEY: usize = 64;
const MAX_PLACEHOLDER_VALUE: usize = 128;
const MAX_PLACEHOLDERS: usize = 32;
const WEIGHT_MIN: i32 = -1_000_000_000;
const WEIGHT_MAX: i32 = 1_000_000_000;

#[derive(Clone, Debug, Default)]
pub struct LuckMeta {
    pub prefix: String,
    pub suffix: String,
    pub group: String,
    pub weight: i32,
}

#[derive(Clone, Debug, Default)]
pub struct PlaceholderUpdate {
    pub pairs: std::collections::HashMap<String, String>,
    pub ts: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyError {
    Disabled,
    NoSecret,
    Malformed,
    BadMac,
    UuidMismatch,
    Expired,
    Replay,
    FieldTooLong,
}

impl LuckMeta {
    pub fn format_tab(&self, lp: &LuckPermsSettings, username: &str) -> String {
        lp.format_tab(
            username,
            &self.prefix,
            &self.suffix,
            &self.group,
            self.weight,
        )
    }
}

/// Accept only a signed proxy payload for this player. `last_ts` is the last
/// accepted timestamp on this connection (0 if none).
pub fn verify_plugin_payload(
    lp: &LuckPermsSettings,
    data: &[u8],
    expected_uuid: Uuid,
    now_ms: i64,
    last_ts: i64,
) -> Result<(LuckMeta, i64), VerifyError> {
    if !lp.enable {
        return Err(VerifyError::Disabled);
    }
    if lp.secret.is_empty() {
        return Err(VerifyError::NoSecret);
    }
    let s = std::str::from_utf8(data).map_err(|_| VerifyError::Malformed)?;
    let mut parts = s.split('\0');
    let fields: [Option<&str>; 8] = std::array::from_fn(|_| parts.next());
    if parts.next().is_some() {
        return Err(VerifyError::Malformed);
    }
    let (uuid_raw, prefix, suffix, group, weight_raw, ts_raw, mac_hex) = match fields {
        [
            Some("v1"),
            Some(uuid),
            Some(prefix),
            Some(suffix),
            Some(group),
            Some(ts),
            Some(mac),
            None,
        ] => (uuid, prefix, suffix, group, "0", ts, mac),
        [
            Some("v2"),
            Some(uuid),
            Some(prefix),
            Some(suffix),
            Some(group),
            Some(weight),
            Some(ts),
            Some(mac),
        ] => (uuid, prefix, suffix, group, weight, ts, mac),
        _ => return Err(VerifyError::Malformed),
    };
    verify_signed_tail(s, mac_hex, &lp.secret)?;
    if prefix.len() > MAX_PREFIX || suffix.len() > MAX_SUFFIX || group.len() > MAX_GROUP {
        return Err(VerifyError::FieldTooLong);
    }
    if !is_safe_field(prefix) || !is_safe_field(suffix) || !is_safe_field(group) {
        return Err(VerifyError::Malformed);
    }
    let uuid = Uuid::parse_str(uuid_raw).map_err(|_| VerifyError::Malformed)?;
    if uuid != expected_uuid {
        return Err(VerifyError::UuidMismatch);
    }
    let ts: i64 = ts_raw.parse().map_err(|_| VerifyError::Malformed)?;
    check_freshness(ts, now_ms, last_ts, lp.max_age_ms)?;
    Ok((
        LuckMeta {
            prefix: prefix.to_string(),
            suffix: suffix.to_string(),
            group: group.to_string(),
            weight: parse_weight(weight_raw),
        },
        ts,
    ))
}

/// Signed custom placeholders from the proxy (or Bungee `Forward` wrapper).
pub fn verify_placeholders_payload(
    lp: &LuckPermsSettings,
    data: &[u8],
    expected_uuid: Uuid,
    now_ms: i64,
    last_ts: i64,
) -> Result<PlaceholderUpdate, VerifyError> {
    if !lp.enable {
        return Err(VerifyError::Disabled);
    }
    if lp.secret.is_empty() {
        return Err(VerifyError::NoSecret);
    }
    let s = std::str::from_utf8(data).map_err(|_| VerifyError::Malformed)?;
    let (fields, mac_hex) = s.rsplit_once('\0').ok_or(VerifyError::Malformed)?;
    verify_signed_tail(s, mac_hex, &lp.secret)?;
    let mut fields = fields.split('\0');
    if fields.next() != Some("v1") {
        return Err(VerifyError::Malformed);
    }
    let uuid_raw = fields.next().ok_or(VerifyError::Malformed)?;
    let ts_raw = fields.next().ok_or(VerifyError::Malformed)?;
    let field_count = fields.clone().take(2 * MAX_PLACEHOLDERS + 1).count();
    if field_count > 2 * MAX_PLACEHOLDERS {
        return Err(VerifyError::FieldTooLong);
    }
    if field_count == 0 || !field_count.is_multiple_of(2) {
        return Err(VerifyError::Malformed);
    }
    let uuid = Uuid::parse_str(uuid_raw).map_err(|_| VerifyError::Malformed)?;
    if uuid != expected_uuid {
        return Err(VerifyError::UuidMismatch);
    }
    let ts: i64 = ts_raw.parse().map_err(|_| VerifyError::Malformed)?;
    check_freshness(ts, now_ms, last_ts, lp.max_age_ms)?;
    let mut pairs = std::collections::HashMap::with_capacity(field_count / 2);
    while let Some(key) = fields.next() {
        let key = normalize_placeholder_key(key);
        let value = fields.next().ok_or(VerifyError::Malformed)?;
        if key.is_empty() || !is_safe_key(&key) {
            return Err(VerifyError::Malformed);
        }
        if key.len() > MAX_PLACEHOLDER_KEY || value.len() > MAX_PLACEHOLDER_VALUE {
            return Err(VerifyError::FieldTooLong);
        }
        if !is_safe_field(value) {
            return Err(VerifyError::Malformed);
        }
        pairs.insert(key, value.to_string());
    }
    Ok(PlaceholderUpdate { pairs, ts })
}

/// If `channel` is BungeeCord, unwrap `Forward` / `ForwardToPlayer` and return
/// `(inner_channel, payload)`. Otherwise `(channel, data)`.
pub fn unwrap_bungee<'a>(channel: &'a str, data: &'a [u8]) -> Option<(&'a str, &'a [u8])> {
    if !LuckPerms::is_bungee_channel(channel) {
        return Some((channel, data));
    }
    let (sub, rest) = read_java_utf(data)?;
    if !sub.eq_ignore_ascii_case("Forward") && !sub.eq_ignore_ascii_case("ForwardToPlayer") {
        return None;
    }
    let (_target, rest) = read_java_utf(rest)?;
    let (inner, rest) = read_java_utf(rest)?;
    if rest.len() < 2 {
        return None;
    }
    let len = u16::from_be_bytes([rest[0], rest[1]]) as usize;
    let body = rest.get(2..2 + len)?;
    Some((inner, body))
}

/// HMAC-signed LuckPerms / placeholder plugin messages from the proxy.
pub fn on_plugin_message(conn: &ClientConnection, channel: &str, data: &[u8]) {
    let lp = &conn.server.config.luckperms;
    if !lp.enable {
        return;
    }
    let Some((inner_ch, payload)) = unwrap_bungee(channel, data) else {
        return;
    };
    let luckperms_channel = lp.is_luckperms_channel(inner_ch);
    if !luckperms_channel && !lp.is_placeholders_channel(inner_ch) {
        return;
    }
    let Some(uuid) = conn.shared.uuid() else {
        return;
    };
    let now = crate::time::now_ms();

    if luckperms_channel {
        let last = conn
            .shared
            .luckperms_last_ts
            .load(std::sync::atomic::Ordering::Relaxed);
        match verify_plugin_payload(lp, payload, uuid, now, last) {
            Ok((meta, ts)) => {
                conn.shared
                    .luckperms_last_ts
                    .store(ts, std::sync::atomic::Ordering::Relaxed);
                apply_meta(conn, meta);
            }
            Err(err) if log::is_debug() => {
                log::debug(format!("ignored luckperms plugin message: {err:?}"));
            }
            Err(_) => {}
        }
        return;
    }

    let last = conn
        .shared
        .placeholders_last_ts
        .load(std::sync::atomic::Ordering::Relaxed);
    match verify_placeholders_payload(lp, payload, uuid, now, last) {
        Ok(update) => {
            conn.shared
                .placeholders_last_ts
                .store(update.ts, std::sync::atomic::Ordering::Relaxed);
            apply_placeholders(conn, update);
        }
        Err(err) if log::is_debug() => {
            log::debug(format!("ignored placeholder plugin message: {err:?}"));
        }
        Err(_) => {}
    }
}

pub fn apply_meta(conn: &ClientConnection, meta: LuckMeta) {
    let name = conn.shared.username().unwrap_or_default();
    let tab = meta.format_tab(&conn.server.config.luckperms, &name);
    let component = Arc::new(hollow_text::parse(&tab));
    {
        let mut p = conn.shared.game_profile.lock().unwrap();
        p.prefix = meta.prefix;
        p.suffix = meta.suffix;
        p.group = meta.group;
        p.weight = meta.weight;
        let weight_s = meta.weight.to_string();
        p.extras
            .insert("luckperms_highest_group_weight".into(), weight_s.clone());
        p.extras.insert("luckperms_weight".into(), weight_s);
        p.tab_name = Some(component);
    }
    if conn.state() == State::Play {
        conn.send_self_tab();
        crate::play::tab_sort::refresh(conn);
    }
}

pub fn apply_placeholders(conn: &ClientConnection, update: PlaceholderUpdate) {
    let name = conn.shared.username().unwrap_or_default();
    let mut tab_dirty = false;
    {
        let mut p = conn.shared.game_profile.lock().unwrap();
        for (key, value) in update.pairs {
            if is_weight_key(&key) {
                let weight = parse_weight(&value);
                p.weight = weight;
                let weight_s = weight.to_string();
                p.extras
                    .insert("luckperms_highest_group_weight".into(), weight_s.clone());
                p.extras.insert("luckperms_weight".into(), weight_s);
                tab_dirty = true;
                continue;
            }
            match key.as_str() {
                "prefix" => {
                    p.prefix = value;
                    tab_dirty = true;
                }
                "suffix" => {
                    p.suffix = value;
                    tab_dirty = true;
                }
                "group" => {
                    p.group = value;
                    tab_dirty = true;
                }
                _ => {
                    let custom_count = p.extras.keys().filter(|k| !is_weight_key(k)).count();
                    if custom_count >= MAX_PLACEHOLDERS && !p.extras.contains_key(&key) {
                        continue;
                    }
                    p.extras.insert(key, value);
                }
            }
        }
        if tab_dirty {
            let meta = LuckMeta {
                prefix: p.prefix.clone(),
                suffix: p.suffix.clone(),
                group: p.group.clone(),
                weight: p.weight,
            };
            p.tab_name = Some(Arc::new(hollow_text::parse(
                &meta.format_tab(&conn.server.config.luckperms, &name),
            )));
        }
    }
    if conn.state() == State::Play {
        if tab_dirty {
            conn.send_self_tab();
        }
        crate::play::tab_sort::refresh(conn);
    }
}

fn check_freshness(ts: i64, now_ms: i64, last_ts: i64, max_age_ms: i64) -> Result<(), VerifyError> {
    if max_age_ms < 0 || now_ms.abs_diff(ts) > max_age_ms as u64 {
        return Err(VerifyError::Expired);
    }
    if ts <= last_ts {
        return Err(VerifyError::Replay);
    }
    Ok(())
}

fn verify_signed_tail(s: &str, mac_hex: &str, secret: &[u8]) -> Result<(), VerifyError> {
    let signed_len = s.len().saturating_sub(mac_hex.len());
    let signed = s.get(..signed_len).ok_or(VerifyError::Malformed)?;
    if !signed.ends_with('\0') {
        return Err(VerifyError::Malformed);
    }
    let mac = decode_hex(mac_hex).ok_or(VerifyError::Malformed)?;
    if !verify_hmac(secret, signed.as_bytes(), &mac) {
        return Err(VerifyError::BadMac);
    }
    Ok(())
}

pub fn parse_weight(raw: &str) -> i32 {
    let n = raw
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or(0.0)
        .round() as i64;
    n.clamp(i64::from(WEIGHT_MIN), i64::from(WEIGHT_MAX)) as i32
}

pub fn is_weight_key(key: &str) -> bool {
    matches!(
        key,
        "luckperms_highest_group_weight" | "luckperms_weight" | "lp_weight" | "weight" | "priority"
    )
}

pub fn normalize_placeholder_key(raw: &str) -> String {
    let s = raw.trim();
    let bytes = s.as_bytes();
    let inner = if s.len() >= 2 {
        let (a, b) = (bytes[0], bytes[s.len() - 1]);
        if (a == b'%' && b == b'%') || (a == b'{' && b == b'}') {
            &s[1..s.len() - 1]
        } else {
            s
        }
    } else {
        s
    };
    inner.trim().to_string()
}

fn is_safe_key(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '.')
}

fn read_java_utf(data: &[u8]) -> Option<(&str, &[u8])> {
    if data.len() < 2 {
        return None;
    }
    let len = u16::from_be_bytes([data[0], data[1]]) as usize;
    let bytes = data.get(2..2 + len)?;
    let s = std::str::from_utf8(bytes).ok()?;
    Some((s, &data[2 + len..]))
}

fn is_safe_field(s: &str) -> bool {
    !s.chars().any(|c| c.is_control() && c != '\u{00a7}')
}

fn verify_hmac(secret: &[u8], signed: &[u8], expected: &[u8]) -> bool {
    let Ok(mut mac) = HmacSha256::new_from_slice(secret) else {
        return false;
    };
    mac.update(signed);
    mac.verify_slice(expected).is_ok()
}

pub fn sign_payload(secret: &[u8], body_without_mac: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("hmac key");
    mac.update(body_without_mac.as_bytes());
    hex_encode(&mac.finalize().into_bytes())
}

fn hex_encode(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(H[(b >> 4) as usize] as char);
        out.push(H[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let b = s.as_bytes();
    for i in 0..32 {
        out[i] = (hex_nibble(b[i * 2])? << 4) | hex_nibble(b[i * 2 + 1])?;
    }
    Some(out)
}

fn hex_nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_handles_extreme_timestamps() {
        assert_eq!(
            check_freshness(i64::MIN, i64::MAX, 0, 15_000),
            Err(VerifyError::Expired)
        );
        assert_eq!(
            check_freshness(i64::MAX, i64::MIN, 0, 15_000),
            Err(VerifyError::Expired)
        );
    }

    fn lp() -> LuckPerms {
        LuckPerms {
            enable: true,
            tab_format: "{prefix}{player}{suffix}".into(),
            channel: "hollow:luckperms".into(),
            placeholders_channel: "hollow:placeholders".into(),
            secret: b"test-secret".to_vec(),
            max_age_ms: 15_000,
        }
    }

    fn body(uuid: Uuid, prefix: &str, suffix: &str, group: &str, ts: i64) -> String {
        format!("v1\0{uuid}\0{prefix}\0{suffix}\0{group}\0{ts}\0")
    }

    fn signed(
        lp: &LuckPerms,
        uuid: Uuid,
        prefix: &str,
        suffix: &str,
        group: &str,
        ts: i64,
    ) -> Vec<u8> {
        let b = body(uuid, prefix, suffix, group, ts);
        let mac = sign_payload(&lp.secret, &b);
        format!("{b}{mac}").into_bytes()
    }

    #[test]
    fn accepts_valid_signed_payload() {
        let lp = lp();
        let uuid = Uuid::nil();
        let data = signed(&lp, uuid, "&c[A] ", " &7*", "admin", 1_000);
        let (meta, ts) = verify_plugin_payload(&lp, &data, uuid, 1_000, 0).unwrap();
        assert_eq!(meta.prefix, "&c[A] ");
        assert_eq!(meta.group, "admin");
        assert_eq!(ts, 1_000);
    }

    #[test]
    fn rejects_unsigned_legacy_payload() {
        let lp = lp();
        let err =
            verify_plugin_payload(&lp, b"[Admin] \0*\0admin", Uuid::nil(), 1_000, 0).unwrap_err();
        assert_eq!(err, VerifyError::Malformed);
    }

    #[test]
    fn rejects_wrong_secret() {
        let lp = lp();
        let uuid = Uuid::nil();
        let b = body(uuid, "x", "", "g", 1_000);
        let mac = sign_payload(b"other", &b);
        let data = format!("{b}{mac}").into_bytes();
        assert_eq!(
            verify_plugin_payload(&lp, &data, uuid, 1_000, 0).unwrap_err(),
            VerifyError::BadMac
        );
    }

    #[test]
    fn rejects_uuid_mismatch() {
        let lp = lp();
        let uuid = Uuid::nil();
        let other = Uuid::from_u128(1);
        let data = signed(&lp, uuid, "p", "", "g", 1_000);
        assert_eq!(
            verify_plugin_payload(&lp, &data, other, 1_000, 0).unwrap_err(),
            VerifyError::UuidMismatch
        );
    }

    #[test]
    fn rejects_expired_and_replay() {
        let lp = lp();
        let uuid = Uuid::nil();
        let data = signed(&lp, uuid, "p", "", "g", 1_000);
        assert_eq!(
            verify_plugin_payload(&lp, &data, uuid, 1_000 + 20_000, 0).unwrap_err(),
            VerifyError::Expired
        );
        assert_eq!(
            verify_plugin_payload(&lp, &data, uuid, 1_000, 1_000).unwrap_err(),
            VerifyError::Replay
        );
    }

    #[test]
    fn rejects_when_secret_missing() {
        let mut lp = lp();
        lp.secret.clear();
        assert_eq!(
            verify_plugin_payload(&lp, b"v1", Uuid::nil(), 0, 0).unwrap_err(),
            VerifyError::NoSecret
        );
    }

    #[test]
    fn tab_format() {
        let lp = lp();
        let meta = LuckMeta {
            prefix: "&c[A] ".into(),
            suffix: " &7*".into(),
            group: "admin".into(),
            weight: 50,
        };
        assert_eq!(meta.format_tab(&lp, "Steve"), "&c[A] Steve &7*");
        let mut lpw = lp;
        lpw.tab_format = "{weight}".into();
        assert_eq!(meta.format_tab(&lpw, "Steve"), "50");
    }

    fn ph_body(uuid: Uuid, ts: i64, pairs: &[(&str, &str)]) -> String {
        let mut s = format!("v1\0{uuid}\0{ts}\0");
        for (k, v) in pairs {
            s.push_str(k);
            s.push('\0');
            s.push_str(v);
            s.push('\0');
        }
        s
    }

    fn ph_signed(lp: &LuckPerms, uuid: Uuid, ts: i64, pairs: &[(&str, &str)]) -> Vec<u8> {
        let b = ph_body(uuid, ts, pairs);
        let mac = sign_payload(&lp.secret, &b);
        format!("{b}{mac}").into_bytes()
    }

    #[test]
    fn v2_accepts_weight() {
        let lp = lp();
        let uuid = Uuid::nil();
        let b = format!("v2\0{uuid}\0[A] \0\0admin\0100\01000\0");
        let mac = sign_payload(&lp.secret, &b);
        let data = format!("{b}{mac}").into_bytes();
        let (meta, ts) = verify_plugin_payload(&lp, &data, uuid, 1_000, 0).unwrap();
        assert_eq!(meta.group, "admin");
        assert_eq!(meta.weight, 100);
        assert_eq!(ts, 1_000);
    }

    #[test]
    fn v1_weight_defaults_to_zero() {
        let lp = lp();
        let uuid = Uuid::nil();
        let data = signed(&lp, uuid, "p", "", "g", 1_000);
        let (meta, _) = verify_plugin_payload(&lp, &data, uuid, 1_000, 0).unwrap();
        assert_eq!(meta.weight, 0);
    }

    #[test]
    fn placeholders_accept_signed_pairs() {
        let lp = lp();
        let uuid = Uuid::nil();
        let data = ph_signed(
            &lp,
            uuid,
            1_000,
            &[
                ("luckperms_highest_group_weight", "80"),
                ("%custom_rank%", "gold"),
            ],
        );
        let up = verify_placeholders_payload(&lp, &data, uuid, 1_000, 0).unwrap();
        assert_eq!(
            up.pairs.get("luckperms_highest_group_weight").unwrap(),
            "80"
        );
        assert_eq!(up.pairs.get("custom_rank").unwrap(), "gold");
    }

    #[test]
    fn placeholders_reject_unsigned_and_bad_mac() {
        let lp = lp();
        assert_eq!(
            verify_placeholders_payload(&lp, b"v1\0x", Uuid::nil(), 0, 0).unwrap_err(),
            VerifyError::Malformed
        );
        let uuid = Uuid::nil();
        let b = ph_body(uuid, 1_000, &[("weight", "1")]);
        let mac = sign_payload(b"other", &b);
        let data = format!("{b}{mac}").into_bytes();
        assert_eq!(
            verify_placeholders_payload(&lp, &data, uuid, 1_000, 0).unwrap_err(),
            VerifyError::BadMac
        );
    }

    #[test]
    fn unwraps_bungee_forward() {
        let mut data = Vec::new();
        fn utf(out: &mut Vec<u8>, s: &str) {
            let b = s.as_bytes();
            out.extend_from_slice(&(b.len() as u16).to_be_bytes());
            out.extend_from_slice(b);
        }
        utf(&mut data, "Forward");
        utf(&mut data, "ALL");
        utf(&mut data, "hollow:placeholders");
        let inner = b"v1\0payload";
        data.extend_from_slice(&(inner.len() as u16).to_be_bytes());
        data.extend_from_slice(inner);
        let (ch, body) = unwrap_bungee("bungeecord:main", &data).unwrap();
        assert_eq!(ch, "hollow:placeholders");
        assert_eq!(body, inner.as_slice());
        assert_eq!(
            unwrap_bungee("hollow:placeholders", b"raw").unwrap(),
            ("hollow:placeholders", b"raw".as_slice())
        );
    }
}
