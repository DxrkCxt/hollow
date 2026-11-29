// SPDX-License-Identifier: GPL-3.0-only

//! LuckPerms settings loaded from YAML. HMAC verify stays in `hollow-server`.

const DEFAULT_MAX_AGE_MS: i64 = 15_000;

#[derive(Clone, Debug)]
pub struct LuckPermsSettings {
    pub enable: bool,
    pub tab_format: String,
    pub channel: String,
    pub placeholders_channel: String,
    pub secret: Vec<u8>,
    pub max_age_ms: i64,
}

impl LuckPermsSettings {
    pub fn disabled() -> Self {
        Self {
            enable: false,
            tab_format: "{prefix}{player}{suffix}".into(),
            channel: "hollow:luckperms".into(),
            placeholders_channel: "hollow:placeholders".into(),
            secret: Vec::new(),
            max_age_ms: DEFAULT_MAX_AGE_MS,
        }
    }

    pub fn format_tab(
        &self,
        username: &str,
        prefix: &str,
        suffix: &str,
        group: &str,
        weight: i32,
    ) -> String {
        // Single-pass token replacement prevents cascading re-expansion (e.g., prefix containing `{player}`).
        let mut out = String::with_capacity(self.tab_format.len() + username.len() + prefix.len());
        let mut rest = self.tab_format.as_str();
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                out.push('{');
                out.push_str(after);
                return out;
            };
            let key = &after[..end];
            match key {
                "prefix" => out.push_str(prefix),
                "suffix" => out.push_str(suffix),
                "group" => out.push_str(group),
                "weight" => out.push_str(&weight.to_string()),
                "player" | "name" | "username" => {
                    for ch in username.chars() {
                        if matches!(ch, '<' | '>' | '\\') {
                            out.push('\\');
                        }
                        out.push(ch);
                    }
                }
                _ => {
                    out.push('{');
                    rest = after;
                    continue;
                }
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }

    pub fn is_luckperms_channel(&self, channel: &str) -> bool {
        !self.channel.is_empty() && channel.eq_ignore_ascii_case(&self.channel)
    }

    pub fn is_placeholders_channel(&self, channel: &str) -> bool {
        !self.placeholders_channel.is_empty()
            && channel.eq_ignore_ascii_case(&self.placeholders_channel)
    }

    pub fn is_bungee_channel(channel: &str) -> bool {
        channel.eq_ignore_ascii_case("BungeeCord")
            || channel.eq_ignore_ascii_case("bungeecord:main")
    }
}

#[derive(Clone, Debug)]
pub struct ScoreboardTeamsSettings {
    pub enable: bool,
    pub case_sensitive: bool,
    pub sorting_types: Vec<String>,
}

impl ScoreboardTeamsSettings {
    pub fn default_types() -> [&'static str; 2] {
        ["LUCKPERMS_WEIGHT", "PLACEHOLDER_A_TO_Z:%player%"]
    }
}

impl Default for ScoreboardTeamsSettings {
    fn default() -> Self {
        Self {
            enable: true,
            case_sensitive: true,
            sorting_types: Self::default_types()
                .into_iter()
                .map(str::to_string)
                .collect(),
        }
    }
}
