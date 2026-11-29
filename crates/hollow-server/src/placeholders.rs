// SPDX-License-Identifier: GPL-3.0-only

//! `{player}`, `{online}`, `{ping}`, … expansion for messages, NPC names, menus.

use std::fmt::Write as _;

#[derive(Clone, Debug, Default)]
pub struct Placeholders {
    pub player: String,
    pub uuid: String,
    pub online: i32,
    pub max: i32,
    pub ping: i32,
    pub version: String,
    pub address: String,
    pub prefix: String,
    pub suffix: String,
    pub group: String,
    pub weight: i32,
    pub protocol: i32,
    pub extras: std::collections::HashMap<String, String>,
}

impl Placeholders {
    pub fn apply(&self, input: &str) -> String {
        if !input.contains('{') {
            return input.to_string();
        }
        let mut date_time = None;
        let mut out = String::with_capacity(input.len() + 8);
        let mut rest = input;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                out.push('{');
                out.push_str(after);
                return out;
            };
            let key = &after[..end];
            if !key.contains('{') {
                let number = match key {
                    "max" if self.max > 0 => Some(self.max),
                    "online" => Some(self.online),
                    "ping" => Some(self.ping),
                    "weight" => Some(self.weight),
                    "player-version-id" | "version-id" | "protocol" => Some(self.protocol),
                    _ => None,
                };
                if let Some(number) = number {
                    let _ = write!(out, "{number}");
                    rest = &after[end + 1..];
                    continue;
                }
                let value = match key {
                    "date" => Some(date_time.get_or_insert_with(utc_date_time).0.as_str()),
                    "time" => Some(date_time.get_or_insert_with(utc_date_time).1.as_str()),
                    _ => self.lookup(key),
                };
                if let Some(val) = value {
                    if matches!(key, "player" | "username" | "name" | "nick") {
                        escape_markup(val, &mut out);
                    } else {
                        out.push_str(val);
                    }
                    rest = &after[end + 1..];
                    continue;
                }
            }
            out.push('{');
            rest = after;
        }
        out.push_str(rest);
        out
    }

    fn lookup(&self, key: &str) -> Option<&str> {
        match key {
            "player" | "username" | "name" | "nick" => Some(self.player.as_str()),
            "uuid" => Some(self.uuid.as_str()),
            "max" => Some("∞"),
            "version" => Some(self.version.as_str()),
            "address" => Some(self.address.as_str()),
            "prefix" => Some(self.prefix.as_str()),
            "suffix" => Some(self.suffix.as_str()),
            "group" => Some(self.group.as_str()),
            "world" => Some("lobby"),
            other => self.extras.get(other).map(String::as_str),
        }
    }
}

fn escape_markup(raw: &str, out: &mut String) {
    for ch in raw.chars() {
        if matches!(ch, '<' | '>' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
}

fn utc_date_time() -> (String, String) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i32;
    let tod = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    let ss = tod % 60;
    (
        format!("{y:04}-{m:02}-{d:02}"),
        format!("{hh:02}:{mm:02}:{ss:02}"),
    )
}

/// Howard Hinnant civil_from_days, UTC.
fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i32 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::Placeholders;

    #[test]
    fn expands_common_tokens() {
        let p = Placeholders {
            player: "Steve".into(),
            uuid: "069a79f4-44e9-4726-a5be-fca90e38aaf5".into(),
            online: 3,
            max: 0,
            ping: 42,
            version: "1.21.4".into(),
            address: "127.0.0.1".into(),
            prefix: String::new(),
            suffix: String::new(),
            group: String::new(),
            weight: 0,
            protocol: 767,
            extras: std::collections::HashMap::new(),
        };
        assert_eq!(
            p.apply("<gray>{player} ({online}/{max}) ping {ping}ms"),
            "<gray>Steve (3/∞) ping 42ms"
        );
        assert_eq!(p.apply("hi {nick}"), "hi Steve");
        assert_eq!(p.apply("no tokens"), "no tokens");
    }

    #[test]
    fn expands_extras_and_leaves_unknown() {
        let mut p = Placeholders {
            player: "Alex".into(),
            ..Placeholders::default()
        };
        p.extras.insert("rank".into(), "gold".into());
        assert_eq!(p.apply("{rank} {player} {missing}"), "gold Alex {missing}");
    }
}
