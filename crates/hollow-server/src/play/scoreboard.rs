// SPDX-License-Identifier: GPL-3.0-only

//! TAB-style sidebar: objective + display slot + per-line teams / scores.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use hollow_data::{Scoreboard, ScoreboardSettings};
use hollow_protocol::registry::Version;
use hollow_text::Component;

use crate::connection::{ClientConnection, ConnShared};
use crate::packets::play::scoreboard::{
    NumberFormat, PacketDisplayScoreboard, PacketResetScore, PacketScoreboardObjective,
    PacketUpdateScore,
};
use crate::packets::play::teams::PacketTeams;
use crate::placeholders::Placeholders;
use crate::server::HollowServer;

const OBJECTIVE: &str = "hollow";

#[derive(Default)]
pub(crate) struct SidebarState {
    ready: bool,
    hidden: bool,
    title: Option<String>,
    lines: Vec<RenderedLine<'static>>,
}

impl SidebarState {
    #[cfg(test)]
    pub(crate) fn has_board(&self) -> bool {
        self.title.is_some()
    }

    fn clear(&mut self, shared: &ConnShared) {
        if self.title.take().is_none() {
            return;
        }
        shared.send_packet(&PacketScoreboardObjective::remove(OBJECTIVE));
        for index in 0..self.lines.len() {
            shared.send_packet(&PacketTeams::remove(team_name(index)));
        }
        self.lines.clear();
    }
}

pub fn on_play_join(conn: &ClientConnection) {
    let settings = &conn.server.config.scoreboard;
    if !settings.enable || settings.boards.is_empty() {
        return;
    }
    let mut state = conn.shared.scoreboard.lock().unwrap();
    state.ready = true;
    state.hidden = settings.hidden_by_default;
    if !state.hidden {
        send_board(&conn.shared, settings, &conn.placeholders(), &mut state);
    }
}

pub fn refresh_shared(server: &Arc<HollowServer>, shared: &ConnShared) {
    let settings = &server.config.scoreboard;
    if !settings.enable || settings.boards.is_empty() || !shared.is_connected() {
        return;
    }
    let mut state = shared.scoreboard.lock().unwrap();
    if !state.ready || state.hidden {
        return;
    }
    send_board(
        shared,
        settings,
        &placeholders_of(shared, server),
        &mut state,
    );
}

pub fn toggle(conn: &ClientConnection) -> bool {
    let settings = &conn.server.config.scoreboard;
    if !settings.enable {
        return false;
    }
    let mut state = conn.shared.scoreboard.lock().unwrap();
    state.hidden = !state.hidden;
    if state.hidden {
        state.clear(&conn.shared);
    } else {
        send_board(&conn.shared, settings, &conn.placeholders(), &mut state);
    }
    !state.hidden
}

fn send_board(
    shared: &ConnShared,
    settings: &ScoreboardSettings,
    ph: &Placeholders,
    state: &mut SidebarState,
) {
    let version = shared.version();
    let Some(board) = select_board(settings, ph, version) else {
        state.clear(shared);
        return;
    };

    let title = expand_text(ph, &board.title);
    if state.title.as_deref() != Some(title.as_ref()) {
        let component = hollow_text::parse(&title);
        if state.title.is_some() {
            shared.send_packet(&PacketScoreboardObjective::update(OBJECTIVE, component));
        } else {
            shared.send_packet(&PacketScoreboardObjective::create(OBJECTIVE, component));
            shared.send_packet(&PacketDisplayScoreboard::sidebar(OBJECTIVE));
        }
        state.title = Some(title.into_owned());
    }

    let modern = version.more_or_equal(Version::V1_20_3);
    let mut visible = 0;
    for raw in &board.lines {
        let line = Scoreboard::parse_line_ref(raw);
        let left = expand_text(ph, line.text);
        if should_hide_line(line.text, &left) {
            continue;
        }
        let line = RenderedLine {
            left,
            right: line.right.map(|right| expand_text(ph, right)),
            score: line.score.unwrap_or(15 - visible as i32),
        };
        let previous = state.lines.get(visible);
        let (team_changed, score_changed) = line.changes_from(previous, modern);
        if team_changed {
            let (prefix, suffix) = line.team_text(version);
            let packet = if previous.is_some() {
                PacketTeams::update_styled(team_name(visible), prefix, suffix)
            } else {
                PacketTeams::create_styled(
                    team_name(visible),
                    &holder_name(visible),
                    prefix,
                    suffix,
                )
            };
            shared.send_packet(&packet);
        }
        if score_changed {
            let format = modern.then(|| match line.right.as_deref() {
                Some(text) => NumberFormat::Fixed(hollow_text::parse(text)),
                None => NumberFormat::Blank,
            });
            shared.send_packet(&PacketUpdateScore::set(
                holder_name(visible),
                OBJECTIVE,
                line.score,
                format,
            ));
        }
        if previous.is_none() {
            state.lines.push(line.into_owned());
        } else if team_changed || score_changed {
            state.lines[visible] = line.into_owned();
        }
        visible += 1;
        if visible == 15 {
            break;
        }
    }

    for index in visible..state.lines.len() {
        let holder = holder_name(index);
        if modern {
            shared.send_packet(&PacketResetScore {
                owner: holder,
                objective: Some(OBJECTIVE.to_string()),
            });
        } else {
            shared.send_packet(&PacketUpdateScore {
                owner: holder,
                objective: OBJECTIVE.to_string(),
                value: 0,
                remove: true,
                number_format: None,
            });
        }
        shared.send_packet(&PacketTeams::remove(team_name(index)));
    }
    state.lines.truncate(visible);
}

struct RenderedLine<'a> {
    left: Cow<'a, str>,
    right: Option<Cow<'a, str>>,
    score: i32,
}

impl RenderedLine<'_> {
    fn changes_from(&self, previous: Option<&Self>, modern: bool) -> (bool, bool) {
        let Some(previous) = previous else {
            return (true, true);
        };
        let right_changed = self.right != previous.right;
        (
            self.left != previous.left || (!modern && right_changed),
            self.score != previous.score || (modern && right_changed),
        )
    }

    fn team_text(&self, version: Version) -> (Component, Component) {
        let right = self.right.as_deref();
        let (prefix, suffix) = if version.less(Version::V1_13) {
            split_legacy(&self.left, right)
        } else if version.less(Version::V1_20_3) {
            (&*self.left, right.unwrap_or(""))
        } else {
            (&*self.left, "")
        };
        (hollow_text::parse(prefix), hollow_text::parse(suffix))
    }

    fn into_owned(self) -> RenderedLine<'static> {
        RenderedLine {
            left: Cow::Owned(self.left.into_owned()),
            right: self.right.map(|right| Cow::Owned(right.into_owned())),
            score: self.score,
        }
    }
}

fn split_legacy<'a>(left: &'a str, right: Option<&'a str>) -> (&'a str, &'a str) {
    let (prefix, rest) = split_at_char(left, 16);
    (prefix, split_at_char(right.unwrap_or(rest), 16).0)
}

fn split_at_char(text: &str, count: usize) -> (&str, &str) {
    let boundary = text
        .char_indices()
        .nth(count)
        .map_or(text.len(), |(index, _)| index);
    text.split_at(boundary)
}

fn select_board<'a>(
    settings: &'a ScoreboardSettings,
    ph: &Placeholders,
    version: Version,
) -> Option<&'a Scoreboard> {
    settings.boards.iter().find(|board| {
        board.display_condition.is_empty()
            || matches_condition(&board.display_condition, ph, version)
    })
}

fn should_hide_line(raw_text: &str, expanded: &str) -> bool {
    if !expanded.trim().is_empty() {
        return false;
    }
    let raw = raw_text.trim();
    if raw.is_empty() {
        return false;
    }
    raw.contains('{') || raw.contains('%')
}

fn holder_name(index: usize) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let a = HEX[(index / 16) % 16] as char;
    let b = HEX[index % 16] as char;
    format!("\u{00a7}{a}\u{00a7}{b}")
}

fn team_name(index: usize) -> String {
    format!("hsb{index:02}")
}

pub fn expand(ph: &Placeholders, input: &str) -> String {
    expand_text(ph, input).into_owned()
}

fn expand_text<'a>(ph: &Placeholders, input: &'a str) -> Cow<'a, str> {
    let bridged = tab_tokens_to_braces(input);
    if bridged.contains('{') {
        Cow::Owned(ph.apply(&bridged))
    } else {
        bridged
    }
}

fn tab_tokens_to_braces(input: &str) -> Cow<'_, str> {
    if !input.contains('%') {
        return Cow::Borrowed(input);
    }
    const TOKENS: &[(&str, &str)] = &[
        ("%player%", "{player}"),
        ("%username%", "{username}"),
        ("%name%", "{name}"),
        ("%nick%", "{nick}"),
        ("%online%", "{online}"),
        ("%max%", "{max}"),
        ("%ping%", "{ping}"),
        ("%uuid%", "{uuid}"),
        ("%version%", "{version}"),
        ("%address%", "{address}"),
        ("%prefix%", "{prefix}"),
        ("%suffix%", "{suffix}"),
        ("%group%", "{group}"),
        ("%weight%", "{weight}"),
        ("%date%", "{date}"),
        ("%time%", "{time}"),
        ("%player-version-id%", "{player-version-id}"),
        ("%world%", "{world}"),
    ];
    let mut out = Cow::Borrowed(input);
    for &(from, to) in TOKENS {
        if out.contains(from) {
            out = Cow::Owned(out.replace(from, to));
        }
    }
    out
}

pub fn matches_condition(expr: &str, ph: &Placeholders, version: Version) -> bool {
    if expr.trim().is_empty() {
        return true;
    }
    expr.split(';')
        .all(|part| eval_clause(part.trim(), ph, version))
}

fn eval_clause(clause: &str, ph: &Placeholders, version: Version) -> bool {
    if clause.is_empty() {
        return true;
    }
    let ops = [">=", "<=", "!=", "=", ">", "<"];
    for op in ops {
        if let Some((left, right)) = clause.split_once(op) {
            let lv = resolve_token(left.trim(), ph, version);
            let rv = resolve_token(right.trim(), ph, version);
            return cmp_values(&lv, &rv, op);
        }
    }
    let v = resolve_token(clause, ph, version);
    v == "true" || v == "1"
}

fn resolve_token(token: &str, ph: &Placeholders, version: Version) -> String {
    let key = token
        .trim()
        .trim_matches('%')
        .trim_matches('{')
        .trim_matches('}');
    match key {
        "player-version-id" | "version-id" | "protocol" => version.protocol_number().to_string(),
        "bedrock" => "false".into(),
        "world" => "lobby".into(),
        other => {
            let needle = format!("{{{other}}}");
            let expanded = ph.apply(&needle);
            if expanded == needle {
                token.to_string()
            } else {
                expanded
            }
        }
    }
}

fn cmp_values(left: &str, right: &str, op: &str) -> bool {
    if let (Ok(l), Ok(r)) = (left.parse::<i64>(), right.parse::<i64>()) {
        return match op {
            "=" => l == r,
            "!=" => l != r,
            ">" => l > r,
            "<" => l < r,
            ">=" => l >= r,
            "<=" => l <= r,
            _ => false,
        };
    }
    match op {
        "=" => left.eq_ignore_ascii_case(right),
        "!=" => !left.eq_ignore_ascii_case(right),
        _ => false,
    }
}

fn placeholders_of(shared: &ConnShared, server: &HollowServer) -> Placeholders {
    let profile = shared.game_profile.lock().unwrap();
    Placeholders {
        player: profile.username.clone().unwrap_or_default(),
        uuid: profile.uuid.map(|u| u.to_string()).unwrap_or_default(),
        online: server.connections.count() as i32,
        max: server.config.max_players,
        ping: shared.ping_ms.load(Ordering::Relaxed),
        version: shared.version().display_name().to_string(),
        address: shared.address(),
        prefix: profile.prefix.clone(),
        suffix: profile.suffix.clone(),
        group: profile.group.clone(),
        weight: profile.weight,
        protocol: shared.version().protocol_number(),
        extras: profile.extras.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hollow_data::ScoreboardSettings;

    #[test]
    fn line_changes_only_touch_the_relevant_packets() {
        let old = RenderedLine {
            left: "Online".into(),
            right: Some("1".into()),
            score: 15,
        };
        let live = RenderedLine {
            left: "Online".into(),
            right: Some("2".into()),
            score: 15,
        };

        assert_eq!(old.changes_from(Some(&old), true), (false, false));
        assert_eq!(live.changes_from(None, true), (true, true));
        assert_eq!(live.changes_from(Some(&old), true), (false, true));
        assert_eq!(live.changes_from(Some(&old), false), (true, false));
    }

    #[test]
    fn condition_version_and() {
        let ph = Placeholders::default();
        assert!(matches_condition(
            "%player-version-id%>=765;%bedrock%=false",
            &ph,
            Version::V1_20_3
        ));
        assert!(!matches_condition(
            "%player-version-id%>=765",
            &ph,
            Version::V1_20_2
        ));
    }

    #[test]
    fn hide_placeholder_only_empty() {
        assert!(should_hide_line("{group}", ""));
        assert!(!should_hide_line("", ""));
        assert!(!should_hide_line("hello", "hello"));
    }

    #[test]
    fn select_first_matching() {
        let settings = ScoreboardSettings {
            enable: true,
            toggle_command: "sb".into(),
            refresh_seconds: 5,
            hidden_by_default: false,
            boards: vec![
                Scoreboard {
                    id: "modern".into(),
                    title: "M".into(),
                    display_condition: "%player-version-id%>=765".into(),
                    lines: vec!["a".into()],
                },
                Scoreboard {
                    id: "legacy".into(),
                    title: "L".into(),
                    display_condition: String::new(),
                    lines: vec!["b".into()],
                },
            ],
        };
        let ph = Placeholders::default();
        assert_eq!(
            select_board(&settings, &ph, Version::V1_20_3).unwrap().id,
            "modern"
        );
        assert_eq!(
            select_board(&settings, &ph, Version::V1_8).unwrap().id,
            "legacy"
        );
    }

    #[test]
    fn tab_percent_tokens() {
        let mut ph = Placeholders {
            player: "Steve".into(),
            online: 3,
            ..Placeholders::default()
        };
        ph.group = "admin".into();
        assert_eq!(expand(&ph, "%player% %online% %group%"), "Steve 3 admin");
    }
}
