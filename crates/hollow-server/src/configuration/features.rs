// SPDX-License-Identifier: GPL-3.0-only

//! Load menus / holograms / NPCs / scoreboards from `settings/<kind>/*.yml`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use hollow_data::{Hologram, Menu, Npc, Scoreboard, ScoreboardSettings};

use super::world::{parse_hologram_node, parse_menu_node, parse_npc_node, parse_scoreboard_node};
use super::yaml::{get_bool, get_i64, get_string, nav};

const DEFAULT_MENU: &str = include_str!("../../resources/settings/menus/servers.yml");
const DEFAULT_HOLOGRAM: &str = include_str!("../../resources/settings/holograms/welcome.yml");
const DEFAULT_NPC: &str = include_str!("../../resources/settings/npcs/play.yml");
const DEFAULT_SCOREBOARDS: &str =
    include_str!("../../resources/settings/scoreboard/scoreboards.yml");

pub fn write_default_settings_tree(root: &Path) {
    let pairs = [
        ("settings/menus/servers.yml", DEFAULT_MENU),
        ("settings/holograms/welcome.yml", DEFAULT_HOLOGRAM),
        ("settings/npcs/play.yml", DEFAULT_NPC),
        ("settings/scoreboard/scoreboards.yml", DEFAULT_SCOREBOARDS),
    ];
    for (rel, body) in pairs {
        let path = root.join(rel);
        if path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, body);
    }
}

pub fn settings_tree_missing(root: &Path) -> bool {
    let settings = root.join("settings");
    !settings.join("menus").is_dir()
        && !settings.join("holograms").is_dir()
        && !settings.join("npcs").is_dir()
        && !settings.join("scoreboard").is_dir()
}

pub fn merge_npcs(inline: Vec<Npc>, root: &Path) -> Vec<Npc> {
    let mut next_id = inline.iter().map(|n| n.entity_id).max().unwrap_or(1000) + 1;
    let mut by_id: HashMap<String, Npc> = inline.into_iter().map(|n| (n.id.clone(), n)).collect();
    for (stem, value) in load_yaml_dir(&root.join("settings/npcs")) {
        for node in feature_docs(&value, "npcs") {
            if let Some(npc) = parse_npc_node(node, &stem, &mut next_id) {
                by_id.insert(npc.id.clone(), npc);
            }
        }
    }
    let mut out: Vec<Npc> = by_id.into_values().collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

pub fn merge_holograms(inline: Vec<Hologram>, root: &Path) -> Vec<Hologram> {
    let mut next_id = inline.iter().map(|h| h.entity_id).max().unwrap_or(2000) + 1;
    let mut by_id: HashMap<String, Hologram> =
        inline.into_iter().map(|h| (h.id.clone(), h)).collect();
    for (stem, value) in load_yaml_dir(&root.join("settings/holograms")) {
        for node in feature_docs(&value, "holograms") {
            if let Some(h) = parse_hologram_node(node, &stem, &mut next_id) {
                by_id.insert(h.id.clone(), h);
            }
        }
    }
    let mut out: Vec<Hologram> = by_id.into_values().collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

pub fn merge_menus(mut menus: HashMap<String, Menu>, root: &Path) -> HashMap<String, Menu> {
    for (stem, value) in load_yaml_dir(&root.join("settings/menus")) {
        if let Some(map) = nav(&value, &["menus"]).and_then(|v| v.as_mapping()) {
            for (k, node) in map {
                let Some(id) = k.as_str() else { continue };
                let menu = parse_menu_node(id, node);
                menus.insert(menu.id.clone(), menu);
            }
        } else if value.is_mapping() {
            let menu = parse_menu_node(&stem, &value);
            menus.insert(menu.id.clone(), menu);
        }
    }
    menus
}

pub fn parse_scoreboard_settings(conf: &serde_norway::Value, root: &Path) -> ScoreboardSettings {
    let node = nav(conf, &["scoreboard"]);
    let enable = node
        .map(|n| get_bool(n, &["enable"], get_bool(n, &["enabled"], true)))
        .unwrap_or(true);
    let toggle_command = node
        .map(|n| {
            let s = get_string(n, &["toggleCommand"], "");
            if s.is_empty() {
                get_string(n, &["toggle-command"], "sb")
            } else {
                s
            }
        })
        .unwrap_or_else(|| "sb".into());
    let refresh_seconds = node
        .map(|n| {
            let v = get_i64(n, &["refreshSeconds"], 0);
            if v > 0 {
                v
            } else {
                get_i64(n, &["refresh-seconds"], 5)
            }
        })
        .unwrap_or(5)
        .clamp(0, 3600) as u64;
    let hidden_by_default = node
        .map(|n| {
            get_bool(
                n,
                &["hiddenByDefault"],
                get_bool(n, &["hidden-by-default"], false),
            )
        })
        .unwrap_or(false);

    let mut boards: Vec<Scoreboard> = Vec::new();
    if let Some(map) = node
        .and_then(|n| nav(n, &["scoreboards"]))
        .and_then(|v| v.as_mapping())
    {
        for (k, board) in map {
            let Some(id) = k.as_str() else { continue };
            boards.push(parse_scoreboard_node(id, board));
        }
    }

    for (stem, value) in load_yaml_dir(&root.join("settings/scoreboard")) {
        if let Some(map) = nav(&value, &["scoreboards"]).and_then(|v| v.as_mapping()) {
            for (k, board) in map {
                let Some(id) = k.as_str() else { continue };
                upsert_board(&mut boards, parse_scoreboard_node(id, board));
            }
        } else if value.is_mapping() {
            upsert_board(&mut boards, parse_scoreboard_node(&stem, &value));
        }
    }

    ScoreboardSettings {
        enable,
        toggle_command,
        refresh_seconds,
        hidden_by_default,
        boards,
    }
}

fn upsert_board(boards: &mut Vec<Scoreboard>, board: Scoreboard) {
    if let Some(existing) = boards.iter_mut().find(|b| b.id == board.id) {
        *existing = board;
    } else {
        boards.push(board);
    }
}

fn feature_docs<'a>(
    value: &'a serde_norway::Value,
    list_key: &str,
) -> Vec<&'a serde_norway::Value> {
    if let Some(seq) = value.as_sequence() {
        return seq.iter().collect();
    }
    if let Some(seq) = nav(value, &[list_key]).and_then(|v| v.as_sequence()) {
        return seq.iter().collect();
    }
    if value.is_mapping() {
        return vec![value];
    }
    Vec::new()
}

fn load_yaml_dir(dir: &Path) -> Vec<(String, serde_norway::Value)> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    let mut out = Vec::new();
    for entry in entries {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != "yml" && ext != "yaml" {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unnamed")
            .to_string();
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_norway::from_str::<serde_norway::Value>(&text) else {
            continue;
        };
        out.push((stem, value));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_tree_writes_single_scoreboard_bundle() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "hollow-default-scoreboards-{}-{unique}",
            std::process::id()
        ));

        write_default_settings_tree(&root);

        let scoreboard_dir = root.join("settings/scoreboard");
        let files: Vec<_> = fs::read_dir(&scoreboard_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .collect();
        assert_eq!(files.len(), 1, "default tree must use one scoreboard file");
        assert_eq!(files[0].file_name().to_string_lossy(), "scoreboards.yml");

        let empty: serde_norway::Value = serde_norway::from_str("{}").unwrap();
        let settings = parse_scoreboard_settings(&empty, &root);
        let ids: Vec<_> = settings
            .boards
            .iter()
            .map(|board| board.id.as_str())
            .collect();
        assert_eq!(ids, ["modern", "compatible"]);
        assert_eq!(
            settings.boards[0].display_condition,
            "%player-version-id%>=765"
        );
        assert!(settings.boards[1].display_condition.is_empty());
        assert_eq!(settings.toggle_command, "sb");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parse_inline_scoreboard_map() {
        let yaml = r#"
scoreboard:
  enable: true
  toggleCommand: board
  scoreboards:
    lobby:
      title: "Hi"
      lines:
        - "A"
        - "B||{online}"
"#;
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let tmp = std::env::temp_dir().join("hollow-sb-test-empty");
        let _ = fs::create_dir_all(&tmp);
        let s = parse_scoreboard_settings(&c, &tmp);
        assert!(s.enable);
        assert_eq!(s.toggle_command, "board");
        assert_eq!(s.boards.len(), 1);
        assert_eq!(s.boards[0].id, "lobby");
        assert_eq!(s.boards[0].lines.len(), 2);
    }

    #[test]
    fn default_feature_files_parse() {
        let mut next = 1001;
        let npc: serde_norway::Value = serde_norway::from_str(DEFAULT_NPC).unwrap();
        let n = parse_npc_node(&npc, "play", &mut next).expect("npc");
        assert_eq!(n.id, "play");

        let mut next = 2001;
        let holo: serde_norway::Value = serde_norway::from_str(DEFAULT_HOLOGRAM).unwrap();
        let h = parse_hologram_node(&holo, "welcome", &mut next).expect("hologram");
        assert_eq!(h.id, "welcome");

        let menu_v: serde_norway::Value = serde_norway::from_str(DEFAULT_MENU).unwrap();
        let menu = parse_menu_node("servers", &menu_v);
        assert_eq!(menu.id, "servers");
        assert_eq!(menu.size, 27);

        let sb: serde_norway::Value = serde_norway::from_str(DEFAULT_SCOREBOARDS).unwrap();
        let board = nav(&sb, &["scoreboards", "modern"]).unwrap();
        let board = parse_scoreboard_node("modern", board);
        assert_eq!(board.id, "modern");
        assert!(board.display_condition.contains("765"));
        assert!(!board.lines.is_empty());
    }
}
