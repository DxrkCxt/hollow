// SPDX-License-Identifier: GPL-3.0-only

//! TAB-compatible tab-list sorting via scoreboard team names.
//!
//! Team-name construction matches NEZNAMY/TAB (`Sorting.constructTeamNames` and
//! the `GROUPS` / `PERMISSIONS` / `PLACEHOLDER*` types): 1 character for
//! predefined lists, 3 for numeric, remaining for A–Z / Z–A, then a unique
//! suffix so the 16-character Mojang team name stays unique.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::connection::ClientConnection;
use crate::connection::client_connection::ConnShared;
use crate::packets::play::player_info::PacketPlayerInfo;
use crate::packets::play::player_info_remove::PacketPlayerInfoRemove;
use crate::packets::play::teams::PacketTeams;
use hollow_protocol::registry::{State, Version};

const TEAM_NAME_LENGTH: usize = 16;
const DEFAULT_NUMBER: f64 = (i32::MAX / 2) as f64;
/// Valid BMP scalar digits excluding NUL (`0x0000`), `'\\'`, and UTF-16 surrogates (`0xD800..=0xDFFF`).
const NUMERIC_BASE: u32 = 0xF7FD; // 63485

const DEFAULT_SORTING_TYPES: &[&str] = &["LUCKPERMS_WEIGHT", "PLACEHOLDER_A_TO_Z:%player%"];

#[derive(Clone, Debug)]
pub struct ScoreboardTeams {
    pub enable: bool,
    pub case_sensitive: bool,
    types: Vec<SortType>,
}

impl Default for ScoreboardTeams {
    fn default() -> Self {
        Self::from_lines(true, true, DEFAULT_SORTING_TYPES.iter().copied())
    }
}

impl ScoreboardTeams {
    pub fn from_settings(s: &hollow_data::ScoreboardTeamsSettings) -> Self {
        Self::from_lines(s.enable, s.case_sensitive, s.sorting_types.iter())
    }

    pub fn from_lines(
        enable: bool,
        case_sensitive: bool,
        lines: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        let types = lines
            .into_iter()
            .filter_map(|l| parse_sort_type(l.as_ref()))
            .collect();
        Self {
            enable,
            case_sensitive,
            types,
        }
    }

    /// TAB short team name (≤16 UTF-16 code units), unique against `used`.
    pub fn team_name(&self, ctx: &SortCtx<'_>, used: &HashSet<String>) -> String {
        let mut short = String::new();
        for ty in &self.types {
            short.push_str(&ty.chars(ctx, self.case_sensitive));
        }
        let max_units = TEAM_NAME_LENGTH - 1;
        if short.encode_utf16().count() > max_units {
            let mut trimmed = String::new();
            let mut units = 0usize;
            for ch in short.chars() {
                let len = ch.len_utf16();
                if units + len > max_units {
                    break;
                }
                trimmed.push(ch);
                units += len;
            }
            short = trimmed;
        }
        unique_team(&short, used)
    }
}

#[derive(Clone, Debug, Default)]
pub struct SortCtx<'a> {
    pub player: &'a str,
    pub group: &'a str,
    pub prefix: &'a str,
    pub suffix: &'a str,
    pub ping: i32,
    pub online: i32,
    pub max: i32,
    pub uuid: &'a str,
    pub version: &'a str,
    pub weight: i32,
    pub extras: HashMap<String, String>,
}

impl SortCtx<'_> {
    fn placeholder(&self, raw: &str) -> String {
        let key = strip_placeholder(raw);
        match key {
            "player" | "player_name" | "username" | "name" | "nick" => self.player.to_string(),
            "group" | "luckperms_primary_group" => self.group.to_string(),
            "prefix" => self.prefix.to_string(),
            "suffix" => self.suffix.to_string(),
            "ping" => self.ping.to_string(),
            "online" => self.online.to_string(),
            "max" => {
                if self.max <= 0 {
                    "0".into()
                } else {
                    self.max.to_string()
                }
            }
            "uuid" => self.uuid.to_string(),
            "version" => self.version.to_string(),
            "health" => "0".into(),
            "luckperms_highest_group_weight"
            | "luckperms_weight"
            | "lp_weight"
            | "weight"
            | "priority" => {
                if let Some(v) = extra_lookup(&self.extras, key) {
                    v
                } else {
                    self.weight.to_string()
                }
            }
            other => extra_lookup(&self.extras, other).unwrap_or_default(),
        }
    }

    fn has_permission(&self, node: &str) -> bool {
        let g = self.group.to_ascii_lowercase();
        if g.is_empty() {
            return false;
        }
        let n = node.to_ascii_lowercase();
        n == g
            || n == format!("group.{g}")
            || n == format!("tab.group.{g}")
            || n.ends_with(&format!(".{g}"))
    }
}

#[derive(Clone, Debug)]
enum SortType {
    Groups(HashMap<String, i32>, usize),
    Permissions(HashMap<String, i32>, Vec<String>, usize),
    Placeholder {
        placeholder: String,
        values: HashMap<String, i32>,
        count: usize,
    },
    AToZ(String),
    ZToA(String),
    LowToHigh(String),
    HighToLow(String),
}

impl SortType {
    fn chars(&self, ctx: &SortCtx<'_>, case_sensitive: bool) -> String {
        match self {
            SortType::Groups(map, count) => {
                let key = ctx.group.to_ascii_lowercase();
                let pos = map.get(&key).copied().unwrap_or(*count as i32 + 1);
                predefined_char(pos)
            }
            SortType::Permissions(map, order, count) => {
                let mut pos = 0;
                for node in order {
                    if ctx.has_permission(node) {
                        pos = map.get(&node.to_ascii_lowercase()).copied().unwrap_or(0);
                        break;
                    }
                }
                if pos == 0 {
                    pos = *count as i32 + 1;
                }
                predefined_char(pos)
            }
            SortType::Placeholder {
                placeholder,
                values,
                count,
            } => {
                let output = tab_color(&ctx.placeholder(placeholder));
                let clean = output.trim().to_ascii_lowercase();
                let pos = values.get(&clean).copied().unwrap_or(*count as i32 + 1);
                predefined_char(pos)
            }
            SortType::AToZ(ph) => {
                let output = ctx.placeholder(ph);
                if case_sensitive {
                    output
                } else {
                    output.to_lowercase()
                }
            }
            SortType::ZToA(ph) => {
                let inverted = invert_az(&ctx.placeholder(ph));
                if case_sensitive {
                    inverted
                } else {
                    inverted.to_lowercase()
                }
            }
            SortType::LowToHigh(ph) => {
                let n = parse_double(&ctx.placeholder(ph));
                compress_number(DEFAULT_NUMBER + n)
            }
            SortType::HighToLow(ph) => {
                let n = parse_double(&ctx.placeholder(ph));
                compress_number(DEFAULT_NUMBER - n)
            }
        }
    }
}

fn parse_sort_type(line: &str) -> Option<SortType> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let (kind, rest) = match line.split_once(':') {
        Some((k, r)) => (k, r),
        None => (line, ""),
    };
    match kind.to_ascii_uppercase().as_str() {
        "GROUPS" => {
            let (map, count) = convert_sorting_elements(rest);
            Some(SortType::Groups(map, count))
        }
        "PERMISSIONS" => {
            let (map, count) = convert_sorting_elements(rest);
            let order: Vec<String> = rest
                .split(',')
                .flat_map(|el| el.split('|'))
                .map(|s| tab_color(&s.trim().to_ascii_lowercase()))
                .filter(|s| !s.is_empty())
                .collect();
            Some(SortType::Permissions(map, order, count))
        }
        "PLACEHOLDER" => {
            let (placeholder, values_raw) = split_placeholder_list(rest)?;
            let (values, count) = convert_sorting_elements(values_raw);
            Some(SortType::Placeholder {
                placeholder: placeholder.to_string(),
                values,
                count,
            })
        }
        "LUCKPERMS_WEIGHT" | "LUCKPERMS" | "WEIGHT" => Some(SortType::HighToLow(
            "%luckperms_highest_group_weight%".into(),
        )),
        "PLACEHOLDER_A_TO_Z" => Some(SortType::AToZ(rest.to_string())),
        "PLACEHOLDER_Z_TO_A" => Some(SortType::ZToA(rest.to_string())),
        "PLACEHOLDER_LOW_TO_HIGH" => Some(SortType::LowToHigh(rest.to_string())),
        "PLACEHOLDER_HIGH_TO_LOW" => Some(SortType::HighToLow(rest.to_string())),
        _ => None,
    }
}

fn split_placeholder_list(options: &str) -> Option<(&str, &str)> {
    // TAB: "%placeholder%:value1,value2"
    if let Some(end) = options.find('%').filter(|&i| i == 0) {
        let close = options[end + 1..].find('%')? + end + 1;
        if options.get(close + 1..close + 2) == Some(":") {
            return Some((&options[..=close], &options[close + 2..]));
        }
    }
    // Hollow: "{placeholder}:value1,value2"
    if let Some(end) = options.find('{').filter(|&i| i == 0) {
        let close = options[end + 1..].find('}')? + end + 1;
        if options.get(close + 1..close + 2) == Some(":") {
            return Some((&options[..=close], &options[close + 2..]));
        }
    }
    None
}

/// TAB `convertSortingElements`: `|` shares a priority, 1 is highest.
fn convert_sorting_elements(list: &str) -> (HashMap<String, i32>, usize) {
    let mut map = HashMap::new();
    let mut index = 1i32;
    let mut count = 0usize;
    if list.is_empty() {
        return (map, 0);
    }
    for element in list.split(',') {
        let mut any = false;
        for part in element.split('|') {
            let key = tab_color(&part.trim().to_ascii_lowercase());
            if key.is_empty() {
                continue;
            }
            map.insert(key, index);
            any = true;
        }
        if any {
            count += 1;
            index += 1;
        }
    }
    (map, count)
}

fn predefined_char(position: i32) -> String {
    char::from_u32((position + 47) as u32)
        .unwrap_or('~')
        .to_string()
}

fn unique_team(prefix: &str, used: &HashSet<String>) -> String {
    let mut id = 'A';
    loop {
        let name = format!("{prefix}{id}");
        if !used.contains(&name) {
            return name;
        }
        let next = char::from_u32(id as u32 + 1).unwrap_or('\0');
        if next == '\0' {
            return name;
        }
        id = next;
    }
}

fn invert_az(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_uppercase() {
                char::from_u32(155 - c as u32).unwrap_or(c)
            } else if c.is_ascii_lowercase() {
                char::from_u32(219 - c as u32).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// TAB `compressNumber`: three monotonically ordered BMP chars, skipping NUL, `'\\'`, and surrogates.
fn compress_number(number: f64) -> String {
    let base = u64::from(NUMERIC_BASE);
    let max_whole = base * base - 1;
    let clamped = if number.is_finite() {
        number.clamp(0.0, max_whole as f64)
    } else if number.is_sign_positive() {
        max_whole as f64
    } else {
        0.0
    };
    let mut whole_part = clamped.floor() as u64;
    let frac = (clamped - whole_part as f64).clamp(0.0, 1.0);
    let decimal = ((frac * (NUMERIC_BASE as f64)) as u32).min(NUMERIC_BASE - 1);
    let mut digits: Vec<char> = Vec::with_capacity(3);
    while whole_part > 0 {
        let digit = (whole_part % base) as u32;
        digits.push(digit_to_char(digit));
        whole_part /= base;
    }
    digits.reverse();
    while digits.len() < 2 {
        digits.insert(0, digit_to_char(0));
    }
    digits.push(digit_to_char(decimal));
    digits.into_iter().collect()
}

fn digit_to_char(digit: u32) -> char {
    let mut code = digit.min(NUMERIC_BASE - 1) + 1; // skip NUL (0x0000)
    if code >= u32::from(b'\\') {
        code += 1;
    }
    if code >= 0xD800 {
        code += 0x0800; // skip UTF-16 surrogates 0xD800..=0xDFFF
    }
    char::from_u32(code).unwrap_or('\u{FFFD}')
}

fn parse_double(s: &str) -> f64 {
    let v: f64 = s.replace(',', ".").parse().unwrap_or(0.0);
    if v.is_finite() { v } else { 0.0 }
}

fn extra_lookup(extras: &HashMap<String, String>, key: &str) -> Option<String> {
    if let Some(v) = extras.get(key) {
        return Some(v.clone());
    }
    extras
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.clone())
}

fn strip_placeholder(raw: &str) -> &str {
    let s = raw.trim();
    let bytes = s.as_bytes();
    if s.len() >= 2 {
        let (a, b) = (bytes[0], bytes[s.len() - 1]);
        if (a == b'%' && b == b'%') || (a == b'{' && b == b'}') {
            return &s[1..s.len() - 1];
        }
    }
    s
}

/// TAB `EnumChatFormat.color`: `&` / `§` codes become `§` + code.
fn tab_color(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if (chars[i] == '&' || chars[i] == '§') && i + 1 < chars.len() {
            let n = chars[i + 1];
            if n.is_ascii_hexdigit() || "klmnorxKLMNORX".contains(n) {
                out.push('§');
                out.push(n.to_ascii_lowercase());
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Play-state wiring
// ---------------------------------------------------------------------------

pub fn on_play_join(conn: &ClientConnection) {
    if conn.server.tab_teams.enable {
        assign_own_team(conn);
    }
    send_full_view(conn);
    announce_join(conn);
}

pub fn refresh(conn: &ClientConnection) {
    if conn.state() != State::Play {
        return;
    }
    let _peers = conn.server.peer_lifecycle.lock().unwrap();
    if !conn.server.tab_teams.enable {
        if conn.server.config.player.tab_self {
            broadcast_player_info(conn);
        }
        return;
    }
    let previous = conn.shared.tab_team.lock().unwrap().clone();
    assign_own_team(conn);
    let current = conn.shared.tab_team.lock().unwrap().clone();
    if previous == current {
        if conn.server.config.player.tab_self {
            broadcast_player_info(conn);
        }
        return;
    }
    if !conn.server.config.player.tab_self {
        return;
    }
    let username = conn.shared.username().unwrap_or_default();
    let team = current.unwrap_or_else(|| "A".into());
    if let Some(old) = previous {
        send_to_viewers(conn, true, |c| {
            c.send_packet(&PacketTeams::remove(&old));
        });
    }
    send_to_viewers(conn, true, |c| {
        c.send_packet(&PacketTeams::create(&team, &username));
    });
    broadcast_player_info(conn);
}

pub fn on_quit(conn: &ClientConnection) {
    let player = &conn.server.config.player;
    if !player.tab_self && !player.see_others {
        return;
    }
    let _guard = conn.server.tab_lock.lock().unwrap();
    let team = conn
        .shared
        .tab_team
        .lock()
        .unwrap()
        .take()
        .filter(|_| player.tab_self)
        .map(PacketTeams::remove);
    let Some(uuid) = conn.shared.uuid() else {
        return;
    };
    let username = conn.shared.username().unwrap_or_default();
    for other in conn.server.connections.all_shared_arc().iter() {
        if !other_is_play_viewer(other, conn.shared.id) {
            continue;
        }
        send_player_remove(other, uuid, &username);
        if let Some(ref packet) = team {
            other.send_packet(packet);
        }
    }
}

fn assign_own_team(conn: &ClientConnection) {
    let _guard = conn.server.tab_lock.lock().unwrap();
    let used = used_team_names(conn);
    let profile = conn.shared.game_profile.lock().unwrap();
    let group = if profile.group.is_empty() {
        "default"
    } else {
        profile.group.as_str()
    };
    let uuid = profile.uuid.map(|u| u.to_string()).unwrap_or_default();
    let version = conn.version().display_name();
    let ctx = SortCtx {
        player: profile.username.as_deref().unwrap_or_default(),
        group,
        prefix: &profile.prefix,
        suffix: &profile.suffix,
        ping: conn
            .shared
            .ping_ms
            .load(std::sync::atomic::Ordering::Relaxed),
        online: conn.server.connections.count() as i32,
        max: conn.server.config.max_players,
        uuid: &uuid,
        version,
        weight: profile.weight,
        extras: profile.extras.clone(),
    };
    let name = conn.server.tab_teams.team_name(&ctx, &used);
    drop(profile);
    *conn.shared.tab_team.lock().unwrap() = Some(name);
}

fn used_team_names(conn: &ClientConnection) -> HashSet<String> {
    let mut used = HashSet::new();
    if conn.server.config.presentation.use_player_list {
        used.insert(fake_team_name(conn));
    }
    for other in conn.server.connections.all_shared_arc().iter() {
        if other.id == conn.shared.id {
            continue;
        }
        if let Some(t) = other.tab_team.lock().unwrap().clone() {
            used.insert(t);
        }
    }
    used
}

fn fake_team_name(conn: &ClientConnection) -> String {
    let name = conn
        .server
        .config
        .presentation
        .player_list_username
        .as_str();
    let ctx = SortCtx {
        player: name,
        group: "default",
        ..SortCtx::default()
    };
    conn.server.tab_teams.team_name(&ctx, &HashSet::new())
}

fn send_full_view(conn: &ClientConnection) {
    if conn.server.tab_teams.enable && conn.server.config.presentation.use_player_list {
        let fake = fake_team_name(conn);
        let uname: String = conn
            .server
            .config
            .presentation
            .player_list_username
            .chars()
            .take(16)
            .collect();
        conn.send_packet(&PacketTeams::create(&fake, &uname));
    }
    if conn.server.config.player.tab_self {
        for other in conn.server.connections.all_shared_arc().iter() {
            if !other_is_play_viewer(other, conn.shared.id) {
                continue;
            }
            if let Some(info) = player_info_from(other, conn.server.config.player.game_mode) {
                conn.send_packet(&info);
            }
            if let (Some(team), Some(name)) =
                (other.tab_team.lock().unwrap().clone(), other.username())
            {
                conn.send_packet(&PacketTeams::create(&team, &name));
            }
        }
    }
    if let (Some(team), Some(name)) = (
        conn.shared.tab_team.lock().unwrap().clone(),
        conn.shared.username(),
    ) {
        conn.send_packet(&PacketTeams::create(&team, &name));
    }
}

fn announce_join(conn: &ClientConnection) {
    if !conn.server.config.player.tab_self {
        return;
    }
    let info = player_info_from(&conn.shared, conn.server.config.player.game_mode);
    let team = info.as_ref().and_then(|info| {
        conn.shared
            .tab_team
            .lock()
            .unwrap()
            .as_ref()
            .map(|team| PacketTeams::create(team, &info.username))
    });
    for other in conn.server.connections.all_shared_arc().iter() {
        if !other_is_play_viewer(other, conn.shared.id) {
            continue;
        }
        if let Some(ref pkt) = info {
            other.send_packet(pkt);
        }
        if let Some(ref packet) = team {
            other.send_packet(packet);
        }
    }
}

fn broadcast_player_info(conn: &ClientConnection) {
    let Some(info) = player_info_from(&conn.shared, conn.server.config.player.game_mode) else {
        return;
    };
    conn.send_packet(&info);
    for other in conn.server.connections.all_shared_arc().iter() {
        if other_is_play_viewer(other, conn.shared.id) {
            other.send_packet(&info);
        }
    }
}

fn send_to_viewers(conn: &ClientConnection, include_self: bool, mut f: impl FnMut(&ConnShared)) {
    if include_self {
        f(&conn.shared);
    }
    for other in conn.server.connections.all_shared_arc().iter() {
        if other_is_play_viewer(other, conn.shared.id) {
            f(other);
        }
    }
}

fn other_is_play_viewer(other: &ConnShared, self_id: u64) -> bool {
    other.id != self_id && other.is_play_ready()
}

fn send_player_remove(shared: &ConnShared, uuid: Uuid, username: &str) {
    if shared.version().more_or_equal(Version::V1_19_3) {
        shared.send_packet(&PacketPlayerInfoRemove {
            uuid,
            username: username.to_string(),
        });
    } else {
        shared.send_packet(&PacketPlayerInfo {
            uuid,
            username: username.to_string(),
            remove: true,
            ..PacketPlayerInfo::default()
        });
    }
}

fn player_info_from(shared: &ConnShared, game_mode: i32) -> Option<PacketPlayerInfo> {
    let profile = shared.game_profile.lock().unwrap();
    let uuid = profile.uuid?;
    let username = profile.username.clone().unwrap_or_else(|| "Player".into());
    Some(PacketPlayerInfo {
        game_mode,
        username,
        uuid,
        properties: profile.properties.clone(),
        listed: true,
        display_name: profile.tab_name.clone(),
        remove: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn teams(lines: &[&str]) -> ScoreboardTeams {
        ScoreboardTeams::from_lines(true, true, lines.iter().copied())
    }

    fn ctx<'a>(player: &'a str, group: &'a str) -> SortCtx<'a> {
        SortCtx {
            player,
            group,
            ..SortCtx::default()
        }
    }

    #[test]
    fn groups_then_name_matches_tab_default() {
        let s = teams(&[
            "GROUPS:owner,admin,mod,helper,builder,vip,default",
            "PLACEHOLDER_A_TO_Z:%player%",
        ]);
        let used = HashSet::new();
        let owner = s.team_name(&ctx("Zed", "owner"), &used);
        let admin_a = s.team_name(&ctx("Alex", "admin"), &used);
        let admin_b = s.team_name(&ctx("Bob", "admin"), &used);
        let def = s.team_name(&ctx("Amy", "default"), &used);
        assert!(owner < admin_a);
        assert!(admin_a < admin_b);
        assert!(admin_b < def);
        assert!(owner.starts_with('0'));
        assert!(admin_a.starts_with('1'));
        assert!(owner.ends_with('A'));
        assert!(owner.chars().count() <= 16);
    }

    #[test]
    fn pipe_shares_priority() {
        let s = teams(&["GROUPS:owner,vip1|vip2,default"]);
        let used = HashSet::new();
        let a = s.team_name(&ctx("a", "vip1"), &used);
        let b = s.team_name(&ctx("a", "vip2"), &used);
        assert_eq!(&a[..a.len() - 1], &b[..b.len() - 1]);
    }

    #[test]
    fn unknown_group_sorts_last() {
        let s = teams(&["GROUPS:owner,admin"]);
        let used = HashSet::new();
        let admin = s.team_name(&ctx("a", "admin"), &used);
        let none = s.team_name(&ctx("a", "guest"), &used);
        assert!(admin < none);
    }

    #[test]
    fn unique_suffix_avoids_collisions() {
        let s = teams(&["GROUPS:default"]);
        let mut used = HashSet::new();
        let a = s.team_name(&ctx("Steve", "default"), &used);
        used.insert(a.clone());
        let b = s.team_name(&ctx("Steve", "default"), &used);
        assert_ne!(a, b);
        assert!(a.ends_with('A'));
        assert!(b.ends_with('B'));
    }

    #[test]
    fn case_insensitive_name_sort() {
        let sensitive = ScoreboardTeams::from_lines(true, true, ["PLACEHOLDER_A_TO_Z:%player%"]);
        let insensitive = ScoreboardTeams::from_lines(true, false, ["PLACEHOLDER_A_TO_Z:%player%"]);
        let used = HashSet::new();
        let s_upper = sensitive.team_name(&ctx("Steve", ""), &used);
        let s_lower = sensitive.team_name(&ctx("steve", ""), &used);
        assert!(s_upper < s_lower);
        let i_upper = insensitive.team_name(&ctx("Steve", ""), &used);
        let i_lower = insensitive.team_name(&ctx("steve", ""), &used);
        assert_eq!(i_upper.to_lowercase(), i_lower.to_lowercase());
    }

    #[test]
    fn z_to_a_inverts_letters() {
        let s = teams(&["PLACEHOLDER_Z_TO_A:%player%"]);
        let used = HashSet::new();
        let a = s.team_name(&ctx("A", ""), &used);
        let z = s.team_name(&ctx("Z", ""), &used);
        assert!(z < a);
    }

    #[test]
    fn high_to_low_numeric() {
        let s = teams(&["PLACEHOLDER_HIGH_TO_LOW:%ping%"]);
        let used = HashSet::new();
        let high = s.team_name(
            &SortCtx {
                player: "a",
                ping: 200,
                ..SortCtx::default()
            },
            &used,
        );
        let low = s.team_name(
            &SortCtx {
                player: "a",
                ping: 10,
                ..SortCtx::default()
            },
            &used,
        );
        assert!(high < low);
        assert_eq!(high.chars().count(), 4); // 3 numeric + unique
    }

    #[test]
    fn placeholder_list_and_braces() {
        let s = teams(&["PLACEHOLDER:%group%:staff,default"]);
        let used = HashSet::new();
        let staff = s.team_name(&ctx("a", "staff"), &used);
        let def = s.team_name(&ctx("a", "default"), &used);
        assert!(staff < def);
        let s2 = teams(&["PLACEHOLDER:{group}:staff,default"]);
        assert_eq!(
            s.team_name(&ctx("a", "staff"), &used).chars().next(),
            s2.team_name(&ctx("a", "staff"), &used).chars().next()
        );
    }

    #[test]
    fn permissions_match_group() {
        let s = teams(&["PERMISSIONS:tab.group.admin,tab.group.default"]);
        let used = HashSet::new();
        let admin = s.team_name(&ctx("a", "admin"), &used);
        let def = s.team_name(&ctx("a", "default"), &used);
        assert!(admin < def);
    }

    #[test]
    fn compress_number_is_three_chars() {
        let s = compress_number(DEFAULT_NUMBER);
        assert_eq!(s.chars().count(), 3);
        assert!(compress_number(DEFAULT_NUMBER + 1.0) > compress_number(DEFAULT_NUMBER));
    }

    #[test]
    fn luckperms_weight_sorts_high_first() {
        let s = ScoreboardTeams::default();
        let used = HashSet::new();
        let high = s.team_name(
            &SortCtx {
                player: "a",
                weight: 200,
                ..SortCtx::default()
            },
            &used,
        );
        let low = s.team_name(
            &SortCtx {
                player: "a",
                weight: 10,
                ..SortCtx::default()
            },
            &used,
        );
        assert!(high < low);
    }

    #[test]
    fn custom_placeholder_from_extras() {
        let s = teams(&["PLACEHOLDER_A_TO_Z:%custom_rank%"]);
        let used = HashSet::new();
        let mut extras = HashMap::new();
        extras.insert("custom_rank".into(), "aaa".into());
        let a = s.team_name(
            &SortCtx {
                extras: extras.clone(),
                ..SortCtx::default()
            },
            &used,
        );
        extras.insert("custom_rank".into(), "zzz".into());
        let z = s.team_name(
            &SortCtx {
                extras,
                ..SortCtx::default()
            },
            &used,
        );
        assert!(a < z);
    }
}
