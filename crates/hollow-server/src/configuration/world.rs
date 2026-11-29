// SPDX-License-Identifier: GPL-3.0-only

//! YAML parsers for world features: actions, NPCs, holograms, menus, join items.

use std::collections::HashMap;

use hollow_data::{
    Billboard, ClickAction, DisplayOverlay, DisplayParams, Hologram, HologramKind, HologramOverlay,
    ItemTransform, JoinItem, JoinItems, Menu, MenuItem, Npc, Quatf, Scoreboard, TextAlign, Vec3f,
};

use super::yaml::{get_bool, get_f32, get_f64, get_i32, get_str, get_string, nav};

pub fn parse_action(node: &serde_norway::Value) -> ClickAction {
    if node.is_null() {
        return ClickAction::None;
    }
    if let Some(s) = node.as_str() {
        return ClickAction::Message {
            text: s.to_string(),
        };
    }
    let kind = get_str(node, &["type"], "").to_ascii_lowercase();
    match kind.as_str() {
        "send_server" | "server" | "connect" => ClickAction::SendServer {
            server: get_string(node, &["server"], ""),
        },
        "open_menu" | "menu" => ClickAction::OpenMenu {
            menu: get_string(node, &["menu"], ""),
        },
        "message" | "msg" | "chat" => ClickAction::Message {
            text: get_string(node, &["text"], ""),
        },
        "close" => ClickAction::Close,
        "custom" | "custom_action" => ClickAction::Custom {
            name: get_string(node, &["name"], ""),
            channel: {
                let c = get_string(node, &["channel"], "");
                if c.is_empty() { None } else { Some(c) }
            },
            data: {
                let d = get_string(node, &["data"], "");
                if d.is_empty() { None } else { Some(d) }
            },
        },
        _ => {
            if nav(node, &["server"]).is_some() {
                ClickAction::SendServer {
                    server: get_string(node, &["server"], ""),
                }
            } else if nav(node, &["menu"]).is_some() {
                ClickAction::OpenMenu {
                    menu: get_string(node, &["menu"], ""),
                }
            } else {
                ClickAction::None
            }
        }
    }
}

pub(super) fn parse_npcs(conf: &serde_norway::Value) -> Vec<Npc> {
    let Some(seq) = nav(conf, &["npcs"]).and_then(|v| v.as_sequence()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut next_id = 1001;
    for node in seq {
        if let Some(npc) = parse_npc_node(node, "", &mut next_id) {
            out.push(npc);
        }
    }
    out
}

pub(super) fn parse_npc_node(
    node: &serde_norway::Value,
    fallback_id: &str,
    next_id: &mut i32,
) -> Option<Npc> {
    let id = get_string(node, &["id"], fallback_id);
    if id.is_empty() {
        return None;
    }
    let entity_id = {
        let n = get_i32(node, &["entityId"], 0);
        if n > 0 {
            n
        } else {
            let e = *next_id;
            *next_id += 1;
            e
        }
    };
    let on_click = nav(node, &["onClick"])
        .map(parse_action)
        .unwrap_or(ClickAction::None);
    Some(Npc {
        id,
        entity_id,
        name: get_string(node, &["name"], ""),
        x: get_f64(node, &["x"], 0.5),
        y: get_f64(node, &["y"], 400.0),
        z: get_f64(node, &["z"], 2.5),
        yaw: get_f32(node, &["yaw"], 0.0),
        pitch: get_f32(node, &["pitch"], 0.0),
        skin_name: {
            let s = get_string(node, &["skin"], "");
            if s.is_empty() { None } else { Some(s) }
        },
        skin_value: nonempty_opt(get_string(node, &["skinValue"], "")),
        skin_signature: nonempty_opt(get_string(node, &["skinSignature"], "")),
        on_click,
    })
}

pub(super) fn parse_holograms(conf: &serde_norway::Value) -> Vec<Hologram> {
    let Some(seq) = nav(conf, &["holograms"]).and_then(|v| v.as_sequence()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut next_id = 2001;
    for node in seq {
        if let Some(h) = parse_hologram_node(node, "", &mut next_id) {
            out.push(h);
        }
    }
    out
}

pub(super) fn parse_hologram_node(
    node: &serde_norway::Value,
    fallback_id: &str,
    next_id: &mut i32,
) -> Option<Hologram> {
    let id = get_string(node, &["id"], fallback_id);
    if id.is_empty() {
        return None;
    }
    let kind = HologramKind::parse(&get_string(node, &["type"], "auto"));
    let modern = parse_hologram_overlay(nav(node, &["modern"]));
    let legacy = parse_hologram_overlay(nav(node, &["legacy"]));
    let lines = parse_hologram_lines(node);
    let entity_id = {
        let n = get_i32(node, &["entityId"], 0);
        if n > 0 {
            n
        } else {
            let e = *next_id;
            let span = hologram_id_span(node, &lines, modern.as_ref(), legacy.as_ref());
            *next_id += span;
            e
        }
    };
    let on_click = nav(node, &["onClick"])
        .map(parse_action)
        .unwrap_or(ClickAction::None);
    Some(Hologram {
        id,
        kind,
        entity_id,
        x: get_f64(node, &["x"], 0.5),
        y: get_f64(node, &["y"], 402.0),
        z: get_f64(node, &["z"], 0.5),
        yaw: get_f32(node, &["yaw"], 0.0),
        pitch: get_f32(node, &["pitch"], 0.0),
        lines,
        billboard: Billboard::parse(&get_string(node, &["billboard"], "center")),
        background: parse_color_int(node, 0x4000_0000),
        see_through: first_key(node, &["seeThrough", "see_through"])
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        shadow: parse_text_shadow(node).unwrap_or(false),
        line_width: first_key(node, &["lineWidth", "line_width"])
            .and_then(|v| v.as_i64())
            .map(|n| n as i32)
            .unwrap_or(200),
        item: get_string(node, &["item"], ""),
        small: get_bool(node, &["small"], true),
        marker: get_bool(node, &["marker"], true),
        display: parse_display_params(node),
        on_click,
        modern,
        legacy,
    })
}

fn parse_hologram_lines(node: &serde_norway::Value) -> Vec<String> {
    nav(node, &["lines"])
        .and_then(|v| v.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_else(|| {
            let t = get_string(node, &["text"], "");
            if t.is_empty() { Vec::new() } else { vec![t] }
        })
}

fn parse_hologram_overlay(node: Option<&serde_norway::Value>) -> Option<HologramOverlay> {
    let node = node?;
    if node.is_null() {
        return None;
    }
    if let Some(s) = node.as_str() {
        return Some(HologramOverlay {
            kind: Some(HologramKind::parse(s)),
            ..HologramOverlay::default()
        });
    }
    if !node.is_mapping() {
        return None;
    }
    let lines = nav(node, &["lines"])
        .and_then(|v| v.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .or_else(|| {
            let t = get_string(node, &["text"], "");
            if t.is_empty() { None } else { Some(vec![t]) }
        });
    let kind_raw = get_string(node, &["type"], "");
    Some(HologramOverlay {
        kind: if kind_raw.is_empty() {
            None
        } else {
            Some(HologramKind::parse(&kind_raw))
        },
        x: nav(node, &["x"]).and_then(|v| v.as_f64()),
        y: nav(node, &["y"]).and_then(|v| v.as_f64()),
        z: nav(node, &["z"]).and_then(|v| v.as_f64()),
        yaw: nav(node, &["yaw"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32),
        pitch: nav(node, &["pitch"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32),
        lines,
        billboard: first_key(node, &["billboard"])
            .and_then(|v| v.as_str())
            .map(Billboard::parse),
        background: first_key(node, &["background"])
            .and_then(|_| parse_color_opt(node, &["background"])),
        see_through: first_key(node, &["seeThrough", "see_through"]).and_then(|v| v.as_bool()),
        shadow: parse_text_shadow(node),
        line_width: first_key(node, &["lineWidth", "line_width"])
            .and_then(|v| v.as_i64())
            .map(|n| n as i32),
        item: {
            let s = get_string(node, &["item"], "");
            if s.is_empty() { None } else { Some(s) }
        },
        small: nav(node, &["small"]).and_then(|v| v.as_bool()),
        marker: nav(node, &["marker"]).and_then(|v| v.as_bool()),
        display: parse_display_overlay(node),
    })
}

fn first_key<'a>(v: &'a serde_norway::Value, names: &[&str]) -> Option<&'a serde_norway::Value> {
    names.iter().find_map(|n| nav(v, &[n]))
}

fn parse_text_shadow(node: &serde_norway::Value) -> Option<bool> {
    first_key(node, &["textShadow", "text_shadow"])
        .and_then(|v| v.as_bool())
        .or_else(|| first_key(node, &["shadow"]).and_then(|v| v.as_bool()))
}

fn parse_display_params(node: &serde_norway::Value) -> DisplayParams {
    DisplayParams::default().overlay(&parse_display_overlay(node))
}

fn parse_display_overlay(node: &serde_norway::Value) -> DisplayOverlay {
    let left_from_euler = parse_euler_rotation(first_key(node, &["rotation"]));
    let left_explicit = parse_quat(first_key(node, &["leftRotation", "left_rotation"]));
    DisplayOverlay {
        translation: parse_vec3(first_key(node, &["translation"]), 0.0),
        scale: parse_vec3(first_key(node, &["scale"]), 1.0),
        left_rotation: left_explicit.or(left_from_euler),
        right_rotation: parse_quat(first_key(node, &["rightRotation", "right_rotation"])),
        brightness: parse_brightness(first_key(node, &["brightness"])),
        view_range: first_key(node, &["viewRange", "view_range"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32),
        shadow_radius: first_key(node, &["shadowRadius", "shadow_radius"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32)
            .or_else(|| parse_shadow_as_radius(node)),
        shadow_strength: first_key(node, &["shadowStrength", "shadow_strength"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32),
        width: first_key(node, &["width"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32),
        height: first_key(node, &["height"])
            .and_then(|v| v.as_f64())
            .map(|f| f as f32),
        glow_color: parse_color_opt(node, &["glowColor", "glow_color"]),
        opacity: parse_opacity(first_key(node, &["opacity", "textOpacity", "text_opacity"])),
        alignment: first_key(node, &["alignment"])
            .and_then(|v| v.as_str())
            .map(TextAlign::parse),
        default_background: first_key(node, &["defaultBackground", "default_background"])
            .and_then(|v| v.as_bool()),
        item_transform: first_key(
            node,
            &[
                "itemDisplay",
                "item_display",
                "displayType",
                "display_type",
                "itemTransform",
                "item_transform",
            ],
        )
        .and_then(|v| v.as_str())
        .map(ItemTransform::parse),
    }
}

/// `shadow: 0.5` (a number) is treated as `shadowRadius`, not the text-shadow flag.
fn parse_shadow_as_radius(node: &serde_norway::Value) -> Option<f32> {
    let v = first_key(node, &["shadow"])?;
    if v.as_bool().is_some() {
        return None;
    }
    v.as_f64().map(|f| f as f32)
}

fn parse_vec3(node: Option<&serde_norway::Value>, missing: f32) -> Option<Vec3f> {
    let node = node?;
    if let Some(n) = node.as_f64() {
        return Some(Vec3f::splat(n as f32));
    }
    if let Some(seq) = node.as_sequence() {
        let nums: Vec<f32> = seq
            .iter()
            .filter_map(|x| x.as_f64().map(|f| f as f32))
            .collect();
        return match nums.as_slice() {
            [s] => Some(Vec3f::splat(*s)),
            [x, y] => Some(Vec3f {
                x: *x,
                y: *y,
                z: missing,
            }),
            [x, y, z, ..] => Some(Vec3f {
                x: *x,
                y: *y,
                z: *z,
            }),
            _ => None,
        };
    }
    if node.is_mapping() {
        let axis = |k: &str| {
            nav(node, &[k])
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(missing)
        };
        return Some(Vec3f {
            x: axis("x"),
            y: axis("y"),
            z: axis("z"),
        });
    }
    None
}

fn parse_quat(node: Option<&serde_norway::Value>) -> Option<Quatf> {
    let node = node?;
    if let Some(seq) = node.as_sequence() {
        let nums: Vec<f32> = seq
            .iter()
            .filter_map(|x| x.as_f64().map(|f| f as f32))
            .collect();
        return match nums.as_slice() {
            [x, y, z] => Some(Quatf::from_euler_deg(*x, *y, *z)),
            [x, y, z, w, ..] => Some(Quatf {
                x: *x,
                y: *y,
                z: *z,
                w: *w,
            }),
            _ => None,
        };
    }
    if node.is_mapping() {
        if nav(node, &["w"]).is_some() {
            let axis = |k: &str, d: f32| {
                nav(node, &[k])
                    .and_then(|v| v.as_f64())
                    .map(|f| f as f32)
                    .unwrap_or(d)
            };
            return Some(Quatf {
                x: axis("x", 0.0),
                y: axis("y", 0.0),
                z: axis("z", 0.0),
                w: axis("w", 1.0),
            });
        }
        return parse_euler_rotation(Some(node));
    }
    None
}

fn parse_euler_rotation(node: Option<&serde_norway::Value>) -> Option<Quatf> {
    let node = node?;
    if let Some(n) = node.as_f64() {
        return Some(Quatf::from_euler_deg(0.0, n as f32, 0.0));
    }
    if let Some(seq) = node.as_sequence() {
        let nums: Vec<f32> = seq
            .iter()
            .filter_map(|x| x.as_f64().map(|f| f as f32))
            .collect();
        return match nums.as_slice() {
            [y] => Some(Quatf::from_euler_deg(0.0, *y, 0.0)),
            [x, y, z, ..] => Some(Quatf::from_euler_deg(*x, *y, *z)),
            _ => None,
        };
    }
    if node.is_mapping() {
        let get = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| nav(node, &[k]))
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(0.0)
        };
        return Some(Quatf::from_euler_deg(
            get(&["x", "pitch"]),
            get(&["y", "yaw"]),
            get(&["z", "roll"]),
        ));
    }
    None
}

fn parse_brightness(node: Option<&serde_norway::Value>) -> Option<i32> {
    let node = node?;
    if let Some(n) = node.as_i64() {
        let n = n as i32;
        if n < 0 {
            return Some(-1);
        }
        if n <= 15 {
            return Some((n << 4) | (n << 20));
        }
        return Some(n);
    }
    if node.is_mapping() {
        let light = |keys: &[&str]| {
            keys.iter()
                .find_map(|k| nav(node, &[k]))
                .and_then(|v| v.as_i64())
                .map(|n| n as i32)
                .unwrap_or(-1)
        };
        let block = light(&["block", "blockLight", "block_light"]);
        let sky = light(&["sky", "skyLight", "sky_light"]);
        if block < 0 && sky < 0 {
            return Some(-1);
        }
        let b = block.clamp(0, 15);
        let s = sky.clamp(0, 15);
        return Some((b << 4) | (s << 20));
    }
    None
}

fn parse_opacity(node: Option<&serde_norway::Value>) -> Option<u8> {
    let node = node?;
    if let Some(n) = node.as_i64() {
        if n < 0 {
            return Some(0xFF);
        }
        return Some(n.clamp(0, 255) as u8);
    }
    if let Some(f) = node.as_f64() {
        if (0.0..=1.0).contains(&f) {
            return Some((f * 255.0).round() as u8);
        }
        return Some(f.clamp(0.0, 255.0) as u8);
    }
    None
}

fn parse_color_opt(node: &serde_norway::Value, keys: &[&str]) -> Option<i32> {
    let v = first_key(node, keys)?;
    if let Some(n) = v.as_i64() {
        return Some(n as i32);
    }
    if let Some(s) = v.as_str() {
        let t = s.trim().trim_start_matches('#');
        if t.eq_ignore_ascii_case("none") {
            return Some(-1);
        }
        if let Ok(n) = i64::from_str_radix(t, 16) {
            return Some(n as i32);
        }
    }
    None
}

fn hologram_id_span(
    _node: &serde_norway::Value,
    lines: &[String],
    modern: Option<&HologramOverlay>,
    legacy: Option<&HologramOverlay>,
) -> i32 {
    let base = lines.len().max(1) as i32;
    let modern_n = modern
        .and_then(|o| o.lines.as_ref())
        .map(|l| l.len().max(1) as i32)
        .unwrap_or(base);
    let legacy_n = legacy
        .and_then(|o| o.lines.as_ref())
        .map(|l| l.len().max(1) as i32)
        .unwrap_or(base);
    modern_n.max(legacy_n).max(base)
}

fn parse_color_int(node: &serde_norway::Value, default: i32) -> i32 {
    if let Some(n) = nav(node, &["background"]).and_then(|v| v.as_i64()) {
        return n as i32;
    }
    if let Some(s) = nav(node, &["background"]).and_then(|v| v.as_str()) {
        let t = s.trim().trim_start_matches('#');
        if let Ok(v) = i64::from_str_radix(t, 16) {
            return v as i32;
        }
    }
    default
}

fn nonempty_opt(s: String) -> Option<String> {
    if s.is_empty() { None } else { Some(s) }
}

pub(super) fn parse_menus(conf: &serde_norway::Value) -> HashMap<String, Menu> {
    let Some(map) = nav(conf, &["menus"]).and_then(|v| v.as_mapping()) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    for (k, node) in map {
        let Some(id) = k.as_str() else { continue };
        let menu = parse_menu_node(id, node);
        out.insert(menu.id.clone(), menu);
    }
    out
}

pub(super) fn parse_menu_node(fallback_id: &str, node: &serde_norway::Value) -> Menu {
    let id = {
        let raw = get_string(node, &["id"], fallback_id);
        if raw.is_empty() {
            fallback_id.to_string()
        } else {
            raw
        }
    };
    let size = (get_i32(node, &["size"], 27) / 9).clamp(1, 6) * 9;
    let mut items = HashMap::new();
    if let Some(item_map) = nav(node, &["items"]).and_then(|v| v.as_mapping()) {
        for (ik, item_node) in item_map {
            let slot = ik
                .as_i64()
                .or_else(|| ik.as_str().and_then(|s| s.parse().ok()))
                .unwrap_or(-1) as i16;
            if !(0..size as i16).contains(&slot) {
                continue;
            }
            let lore = nav(item_node, &["lore"])
                .and_then(|v| v.as_sequence())
                .map(|seq| {
                    seq.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            items.insert(
                slot,
                MenuItem {
                    material: get_string(item_node, &["material"], "paper"),
                    name: get_string(item_node, &["name"], ""),
                    lore,
                    amount: get_i32(item_node, &["amount"], 1).max(1),
                    on_click: nav(item_node, &["onClick"])
                        .map(parse_action)
                        .unwrap_or(ClickAction::None),
                },
            );
        }
    }
    Menu {
        id: id.clone(),
        title: get_string(node, &["title"], &id),
        size,
        items,
    }
}

pub(super) fn parse_scoreboard_node(fallback_id: &str, node: &serde_norway::Value) -> Scoreboard {
    let id = {
        let raw = get_string(node, &["id"], fallback_id);
        if raw.is_empty() {
            fallback_id.to_string()
        } else {
            raw
        }
    };
    let display_condition = {
        let a = get_string(node, &["display-condition"], "");
        if a.is_empty() {
            get_string(node, &["displayCondition"], "")
        } else {
            a
        }
    };
    let lines = nav(node, &["lines"])
        .and_then(|v| v.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Scoreboard {
        id: id.clone(),
        title: get_string(node, &["title"], &id),
        display_condition,
        lines,
    }
}

pub(super) fn parse_join_items(conf: &serde_norway::Value) -> JoinItems {
    let join_items = nav(conf, &["joinItems"]);
    let hotbar = nav(conf, &["hotbar"]);
    let Some(root) = join_items.or(hotbar) else {
        return JoinItems::default();
    };
    let enable = join_items
        .and_then(|v| v.as_mapping())
        .and_then(|m| m.get("enable"))
        .and_then(|v| v.as_bool())
        .or_else(|| {
            hotbar
                .and_then(|v| v.as_mapping())
                .and_then(|m| m.get("enable"))
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(true);
    let locked = join_items
        .and_then(|v| v.as_mapping())
        .and_then(|m| m.get("locked"))
        .and_then(|v| v.as_bool())
        .or_else(|| {
            hotbar
                .and_then(|v| v.as_mapping())
                .and_then(|m| m.get("locked"))
                .and_then(|v| v.as_bool())
        })
        .unwrap_or(true);
    let seq = nav(root, &["items"])
        .or_else(|| hotbar.and_then(|h| nav(h, &["items"])))
        .and_then(|v| v.as_sequence())
        .cloned()
        .unwrap_or_default();
    let mut items = Vec::new();
    for node in &seq {
        let slot = get_i32(node, &["slot"], 0).clamp(0, 40) as i16;
        let lore = nav(node, &["lore"])
            .and_then(|v| v.as_sequence())
            .map(|s| {
                s.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let on_click = nav(node, &["onClick"])
            .or_else(|| nav(node, &["onInteract"]))
            .map(parse_action)
            .unwrap_or(ClickAction::None);
        items.push(JoinItem {
            slot,
            material: get_string(node, &["material"], "compass"),
            name: get_string(node, &["name"], ""),
            lore,
            amount: get_i32(node, &["amount"], 1).max(1),
            on_click,
        });
    }
    JoinItems {
        enable,
        locked,
        items,
    }
}

#[cfg(test)]
mod action_tests {
    use super::*;

    #[test]
    fn parse_join_items_hotbar() {
        let yaml = r#"
joinItems:
  enable: true
  locked: true
  items:
    - slot: 0
      material: compass
      name: "<green>Menu"
      onClick:
        type: open_menu
        menu: servers
"#;
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let j = parse_join_items(&c);
        assert!(j.enable && j.locked);
        assert_eq!(j.items.len(), 1);
        assert_eq!(j.items[0].slot, 0);
        assert_eq!(j.items[0].protocol_slot(), 36);
        match &j.items[0].on_click {
            ClickAction::OpenMenu { menu } => assert_eq!(menu, "servers"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parse_send_server_action() {
        let v: serde_norway::Value =
            serde_norway::from_str("type: send_server\nserver: lobby\n").unwrap();
        match parse_action(&v) {
            ClickAction::SendServer { server } => assert_eq!(server, "lobby"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parse_text_hologram() {
        let yaml = r#"
holograms:
  - id: welcome
    type: text_display
    y: 402
    lines:
      - "<white>Hello"
      - "{online} online"
"#;
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let holos = parse_holograms(&c);
        assert_eq!(holos.len(), 1);
        assert_eq!(holos[0].kind, HologramKind::TextDisplay);
        assert_eq!(holos[0].lines.len(), 2);
        assert_eq!(holos[0].entity_id, 2001);
    }

    #[test]
    fn parse_auto_dual_hologram() {
        let yaml = r#"
holograms:
  - id: welcome
    type: auto
    x: 0.5
    z: 0.5
    modern:
      type: text_display
      y: 403
      lines:
        - "<gradient:blue:white>Hollow"
    legacy:
      type: armor_stand
      y: 401
      lines:
        - "&bHollow"
        - "&7old"
"#;
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let holos = parse_holograms(&c);
        assert_eq!(holos.len(), 1);
        assert_eq!(holos[0].kind, HologramKind::Auto);
        assert_eq!(holos[0].entity_span(), 2);
        let modern = holos[0].resolve(true);
        assert_eq!(modern.kind, HologramKind::TextDisplay);
        assert!((modern.y - 403.0).abs() < 1e-9);
        let legacy = holos[0].resolve(false);
        assert_eq!(legacy.kind, HologramKind::ArmorStand);
        assert_eq!(legacy.lines.len(), 2);
    }

    #[test]
    fn parse_modern_display_params() {
        let yaml = r##"
holograms:
  - id: welcome
    type: auto
    modern:
      type: text_display
      y: 403
      shadow: true
      seeThrough: false
      alignment: left
      opacity: 200
      scale: 1.5
      translation: [0, 0.2, 0]
      viewRange: 2
      shadowRadius: 0.4
      shadowStrength: 0.8
      defaultBackground: false
      background: "#80000000"
      brightness:
        block: 15
        sky: 15
      itemDisplay: gui
      lines:
        - "<white>Hi"
    legacy:
      type: armor_stand
"##;
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let holos = parse_holograms(&c);
        let modern = holos[0].resolve(true);
        assert!(modern.shadow);
        assert!(!modern.see_through);
        assert_eq!(modern.display.alignment, TextAlign::Left);
        assert_eq!(modern.display.opacity, 200);
        assert_eq!(modern.display.scale, Vec3f::splat(1.5));
        assert!((modern.display.translation.y - 0.2).abs() < 1e-5);
        assert!((modern.display.view_range - 2.0).abs() < 1e-5);
        assert!((modern.display.shadow_radius - 0.4).abs() < 1e-5);
        assert!((modern.display.shadow_strength - 0.8).abs() < 1e-5);
        assert_eq!(modern.display.default_background, Some(false));
        assert_eq!(modern.background, 0x8000_0000u32 as i32);
        assert_eq!(modern.display.brightness, (15 << 4) | (15 << 20));
        assert_eq!(modern.display.item_transform, ItemTransform::Gui);
        assert_eq!(modern.text_style_flags() & 0x01, 0x01);
        assert_eq!(modern.text_style_flags() & 0x02, 0);
        assert_eq!(modern.text_style_flags() & 0x04, 0);
        assert_eq!(modern.text_style_flags() & 0x08, 0x08);
    }

    #[test]
    fn parse_shadow_number_as_radius() {
        let yaml = r#"
holograms:
  - id: blob
    type: text_display
    modern:
      shadow: 0.5
"#;
        let c: serde_norway::Value = serde_norway::from_str(yaml).unwrap();
        let modern = parse_holograms(&c)[0].resolve(true);
        assert!(!modern.shadow);
        assert!((modern.display.shadow_radius - 0.5).abs() < 1e-5);
    }

    #[test]
    fn parse_custom_action() {
        let v: serde_norway::Value =
            serde_norway::from_str("type: custom\nname: warp\ndata: a\n").unwrap();
        match parse_action(&v) {
            ClickAction::Custom { name, data, .. } => {
                assert_eq!(name, "warp");
                assert_eq!(data.as_deref(), Some("a"));
            }
            other => panic!("{other:?}"),
        }
    }
}
