// SPDX-License-Identifier: GPL-3.0-only

//! Per-version `minecraft:item` protocol IDs.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use hollow_protocol::registry::Version;

struct Table {
    by_name: HashMap<String, i32>,
    paper: i32,
}

pub(crate) fn read_id_table(gz: &[u8]) -> HashMap<String, i32> {
    let mut dec = GzDecoder::new(gz);
    let mut s = String::new();
    if dec.read_to_string(&mut s).is_err() {
        return HashMap::new();
    }
    let mut by_name = HashMap::new();
    for line in s.lines() {
        let Some((name, id)) = line.split_once('\t') else {
            continue;
        };
        if let Ok(id) = id.parse::<i32>() {
            by_name.insert(name.to_string(), id);
        }
    }
    by_name
}

fn table(version: Version) -> &'static Table {
    macro_rules! embedded {
        ($release:literal) => {{
            static TABLE: OnceLock<Table> = OnceLock::new();
            TABLE.get_or_init(|| {
                let by_name = read_id_table(include_bytes!(concat!(
                    "../resources/items/",
                    $release,
                    ".txt.gz"
                )));
                let paper = by_name.get("paper").copied().unwrap_or(1);
                Table { by_name, paper }
            })
        }};
    }

    if version.more_or_equal(Version::V26_3) {
        embedded!("26.3")
    } else if version.more_or_equal(Version::V26_2) {
        embedded!("26.2")
    } else if version.more_or_equal(Version::V26_1) {
        embedded!("26.1")
    } else if version.more_or_equal(Version::V1_21_11) {
        embedded!("1.21.11")
    } else if version.more_or_equal(Version::V1_21_9) {
        embedded!("1.21.9")
    } else if version.more_or_equal(Version::V1_21_7) {
        embedded!("1.21.8")
    } else if version.more_or_equal(Version::V1_21_6) {
        embedded!("1.21.6")
    } else if version.more_or_equal(Version::V1_21_5) {
        embedded!("1.21.5")
    } else if version.more_or_equal(Version::V1_21_4) {
        embedded!("1.21.4")
    } else if version.more_or_equal(Version::V1_21_2) {
        embedded!("1.21.3")
    } else if version.more_or_equal(Version::V1_21) {
        embedded!("1.21.1")
    } else if version.more_or_equal(Version::V1_20_5) {
        embedded!("1.20.5")
    } else if version.more_or_equal(Version::V1_20_3) {
        embedded!("1.20.3")
    } else if version.more_or_equal(Version::V1_20) {
        embedded!("1.20")
    } else if version.more_or_equal(Version::V1_19_4) {
        embedded!("1.19.4")
    } else if version.more_or_equal(Version::V1_19_3) {
        embedded!("1.19.3")
    } else if version.more_or_equal(Version::V1_19) {
        embedded!("1.19")
    } else if version.more_or_equal(Version::V1_18) {
        embedded!("1.18")
    } else if version.more_or_equal(Version::V1_17) {
        embedded!("1.17")
    } else if version.more_or_equal(Version::V1_16_2) {
        embedded!("1.16.2")
    } else if version.more_or_equal(Version::V1_16) {
        embedded!("1.16.1")
    } else if version.more_or_equal(Version::V1_15) {
        embedded!("1.15.2")
    } else if version.more_or_equal(Version::V1_14) {
        embedded!("1.14.4")
    } else {
        embedded!("1.13.2")
    }
}

/// Protocol item id for `name` (no `minecraft:` prefix). Unknown names → paper.
pub fn item_id(name: &str, version: Version) -> i32 {
    let table = table(version);
    *table.by_name.get(name).unwrap_or(&table.paper)
}

/// Protocol ID of an actual item, without substituting a fallback item.
pub fn known_item_id(name: &str, version: Version) -> Option<i32> {
    table(version).by_name.get(name).copied()
}

/// Pre-flattening (id, damage) pair. Unknown names → paper.
pub fn legacy_item(name: &str) -> (i16, i16) {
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
        _ => (339, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_is_known_on_each_table() {
        for v in [
            Version::V1_13,
            Version::V1_14_4,
            Version::V1_15_2,
            Version::V1_16_1,
            Version::V1_16_4,
            Version::V1_17_1,
            Version::V1_18_2,
            Version::V1_19,
            Version::V1_19_3,
            Version::V1_19_4,
            Version::V1_20,
            Version::V1_20_3,
            Version::V1_20_5,
            Version::V1_21_2,
            Version::V1_21_4,
            Version::V1_21_6,
            Version::V1_21_9,
            Version::V1_21_11,
            Version::V26_1,
            Version::V26_2,
            Version::V26_3,
        ] {
            assert!(item_id("paper", v) > 0, "{v:?}");
        }
        // Distinct intermediate tables: 1.14 added bell (absent in 1.13.2),
        // 1.15 added honey_bottle (absent in 1.14.4), 1.21.9 added copper_lantern.
        assert!(known_item_id("bell", Version::V1_13_2).is_none());
        assert!(known_item_id("bell", Version::V1_14).is_some());
        assert!(known_item_id("honey_bottle", Version::V1_14_4).is_none());
        assert!(known_item_id("honey_bottle", Version::V1_15).is_some());
        assert!(known_item_id("copper_lantern", Version::V1_21_7).is_none());
        assert!(known_item_id("copper_lantern", Version::V1_21_9).is_some());
    }

    #[test]
    fn grass_block_1_21_4_matches_old_table() {
        assert_eq!(item_id("grass_block", Version::V1_21_4), 27);
    }

    #[test]
    fn v26_3_uses_release_item_ids() {
        assert_eq!(item_id("poplar_planks", Version::V26_3), 72);
        assert_eq!(item_id("paper", Version::V26_3), 1145);
    }

    #[test]
    fn netherite_is_known_from_1_16() {
        let paper_13 = item_id("paper", Version::V1_13_2);
        assert_eq!(item_id("netherite_ingot", Version::V1_13_2), paper_13);
        assert_ne!(item_id("netherite_ingot", Version::V1_16_4), paper_13);
        assert!(item_id("netherite_ingot", Version::V1_16_4) > 0);
    }
}
