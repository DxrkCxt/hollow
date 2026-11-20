// SPDX-License-Identifier: GPL-3.0-only

//! TAB-style sidebar scoreboard loaded from `settings/scoreboard/*.yml`.

#[derive(Clone, Debug)]
pub struct ScoreboardSettings {
    pub enable: bool,
    pub toggle_command: String,
    pub refresh_seconds: u64,
    pub hidden_by_default: bool,
    pub boards: Vec<Scoreboard>,
}

impl Default for ScoreboardSettings {
    fn default() -> Self {
        Self {
            enable: true,
            toggle_command: "sb".into(),
            refresh_seconds: 5,
            hidden_by_default: false,
            boards: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scoreboard {
    pub id: String,
    pub title: String,
    pub display_condition: String,
    pub lines: Vec<String>,
}

impl Scoreboard {
    /// TAB `||` line: `text`, `text||right`, `text||right||score`, `text||||score`.
    pub fn parse_line(raw: &str) -> ScoreboardLine {
        let line = Self::parse_line_ref(raw);
        ScoreboardLine {
            text: line.text.to_owned(),
            right: line.right.map(str::to_owned),
            score: line.score,
            long: line.long,
        }
    }

    /// Read a configured line without allocating copies of the text.
    pub fn parse_line_ref(raw: &str) -> ScoreboardLineRef<'_> {
        let long = raw.strip_prefix("Long|");
        let mut parts = long.unwrap_or(raw).splitn(3, "||");
        ScoreboardLineRef {
            text: parts.next().unwrap_or(""),
            right: parts.next().filter(|text| !text.is_empty()),
            score: parts.next().and_then(|score| score.trim().parse().ok()),
            long: long.is_some(),
        }
    }
}

pub struct ScoreboardLineRef<'a> {
    pub text: &'a str,
    pub right: Option<&'a str>,
    pub score: Option<i32>,
    pub long: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreboardLine {
    pub text: String,
    pub right: Option<String>,
    pub score: Option<i32>,
    pub long: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tab_line_forms() {
        let a = Scoreboard::parse_line("Left");
        assert_eq!(a.text, "Left");
        assert!(a.right.is_none());
        assert!(a.score.is_none());

        let b = Scoreboard::parse_line("* Online:||{online}");
        assert_eq!(b.text, "* Online:");
        assert_eq!(b.right.as_deref(), Some("{online}"));

        let c = Scoreboard::parse_line("Ping||||42");
        assert_eq!(c.text, "Ping");
        assert!(c.right.is_none());
        assert_eq!(c.score, Some(42));

        let d = Scoreboard::parse_line("Long|hello||world||3");
        assert!(d.long);
        assert_eq!(d.text, "hello");
        assert_eq!(d.right.as_deref(), Some("world"));
        assert_eq!(d.score, Some(3));
    }
}
