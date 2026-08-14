// SPDX-License-Identifier: GPL-3.0-only

//! Slot encoding for a small, versioned material set.

use crab_nbt::{NbtCompound, NbtTag};
use hollow_protocol::ByteMessage;
use hollow_protocol::registry::Version;
use hollow_text::{self, Component};

use crate::placeholders::Placeholders;

pub fn write_named_slot(
    buf: &mut ByteMessage,
    version: Version,
    material: &str,
    amount: i32,
    name: &str,
    lore: &[String],
    ph: &Placeholders,
) {
    let count = amount.clamp(1, 64) as i8;
    let key = normalize(material);
    if version.less(Version::V1_13) {
        let (id, dmg) = legacy_id(&key);
        buf.write_i16(id);
        if id < 0 {
            return;
        }
        buf.write_i8(count);
        buf.write_i16(dmg);
        write_display_nbt(buf, version, name, lore, ph);
        return;
    }
    let id = modern_id(&key, version);
    if version.more_or_equal(Version::V1_20_5) {
        buf.write_var_int(count as i32);
        buf.write_var_int(id);
        buf.write_var_int(0); // components to add
        buf.write_var_int(0); // components to remove
        return;
    }
    buf.write_bool(true);
    buf.write_var_int(id);
    buf.write_i8(count);
    write_display_nbt(buf, version, name, lore, ph);
}

pub fn write_empty_slot(buf: &mut ByteMessage, version: Version) {
    if version.less(Version::V1_13) {
        buf.write_i16(-1);
    } else if version.more_or_equal(Version::V1_20_5) {
        buf.write_var_int(0);
    } else {
        buf.write_bool(false);
    }
}

fn write_display_nbt(
    buf: &mut ByteMessage,
    version: Version,
    name: &str,
    lore: &[String],
    ph: &Placeholders,
) {
    let mut display = NbtCompound::new();
    let name_json = component_json(&ph.apply(name), version);
    display
        .child_tags
        .push(("Name".into(), NbtTag::String(name_json)));
    if !lore.is_empty() {
        let lines: Vec<NbtTag> = lore
            .iter()
            .map(|l| NbtTag::String(component_json(&ph.apply(l), version)))
            .collect();
        display
            .child_tags
            .push(("Lore".into(), NbtTag::List(lines)));
    }
    let mut root = NbtCompound::new();
    root.child_tags
        .push(("display".into(), NbtTag::Compound(display)));
    buf.write_compound_tag(&root, version);
}

fn component_json(text: &str, version: Version) -> String {
    let c: Component = hollow_text::parse(text);
    hollow_text::gson::serialize(&c, hollow_text::gson::profile_for(version))
}

fn normalize(material: &str) -> String {
    material
        .trim()
        .trim_start_matches("minecraft:")
        .to_ascii_lowercase()
}

fn legacy_id(name: &str) -> (i16, i16) {
    match name {
        "air" => (-1, 0),
        "stone" => (1, 0),
        "grass_block" | "grass" => (2, 0),
        "dirt" => (3, 0),
        "glass" => (20, 0),
        "chest" => (54, 0),
        "oak_door" | "wooden_door" => (324, 0),
        "oak_sign" | "sign" => (323, 0),
        "diamond" => (264, 0),
        "paper" => (339, 0),
        "book" => (340, 0),
        "compass" => (345, 0),
        "clock" => (347, 0),
        "ender_pearl" => (368, 0),
        "emerald" => (388, 0),
        "player_head" | "skull" => (397, 3),
        "nether_star" => (399, 0),
        "barrier" => (166, 0),
        "gray_stained_glass_pane" => (160, 7),
        _ => (339, 0), // paper
    }
}

fn modern_id(name: &str, version: Version) -> i32 {
    // Approximate registry ids per generation. Unknown names fall back to paper.
    if version.more_or_equal(Version::V1_21_11) {
        return id_1_21_11(name);
    }
    if version.more_or_equal(Version::V1_20_5) {
        return id_1_21_4(name);
    }
    if version.more_or_equal(Version::V1_19) {
        return id_1_19_4(name);
    }
    id_1_13(name)
}

fn id_1_13(name: &str) -> i32 {
    match name {
        "grass_block" => 8,
        "barrier" => 279,
        "gray_stained_glass_pane" => 334,
        "oak_door" => 461,
        "diamond" => 481,
        "paper" => 561,
        "book" => 562,
        "compass" => 567,
        "clock" => 569,
        "ender_pearl" => 624,
        "emerald" => 694,
        "player_head" => 705,
        "nether_star" => 710,
        "stone" => 1,
        _ => 561,
    }
}

fn id_1_19_4(name: &str) -> i32 {
    match name {
        "grass_block" => 14,
        "barrier" => 419,
        "gray_stained_glass_pane" => 470,
        "oak_door" => 685,
        "diamond" => 760,
        "emerald" => 761,
        "oak_sign" => 842,
        "paper" => 880,
        "book" => 881,
        "compass" => 884,
        "clock" => 888,
        "ender_pearl" => 948,
        "player_head" => 1055,
        "nether_star" => 1060,
        "stone" => 1,
        _ => 880,
    }
}

fn id_1_21_4(name: &str) -> i32 {
    match name {
        "grass_block" => 27,
        "barrier" => 466,
        "gray_stained_glass_pane" => 517,
        "oak_door" => 736,
        "diamond" => 836,
        "emerald" => 837,
        "oak_sign" => 917,
        "paper" => 957,
        "book" => 958,
        "compass" => 961,
        "clock" => 981,
        "ender_pearl" => 1042,
        "player_head" => 1156,
        "nether_star" => 1161,
        "stone" => 1,
        _ => 957,
    }
}

fn id_1_21_11(name: &str) -> i32 {
    match name {
        "grass_block" => 27,
        "barrier" => 502,
        "gray_stained_glass_pane" => 553,
        "oak_door" => 780,
        "diamond" => 898,
        "emerald" => 899,
        "oak_sign" => 988,
        "paper" => 1028,
        "book" => 1029,
        "compass" => 1034,
        "clock" => 1054,
        "ender_pearl" => 1115,
        "player_head" => 1235,
        "nether_star" => 1240,
        "stone" => 1,
        _ => 1028,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_legacy_is_minus_one() {
        let mut buf = ByteMessage::new();
        write_empty_slot(&mut buf, Version::V1_8);
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        assert_eq!(r.read_i16().unwrap(), -1);
    }

    #[test]
    fn empty_modern_is_false() {
        let mut buf = ByteMessage::new();
        write_empty_slot(&mut buf, Version::V1_16_4);
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        assert!(!r.read_bool().unwrap());
    }
}
