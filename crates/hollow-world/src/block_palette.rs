// SPDX-License-Identifier: GPL-3.0-only

//! Per-version block-state IDs used when encoding schematic chunks.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use hollow_protocol::registry::Version;

const TRANSPARENT: u16 = 1 << 8;
const MOTION_BLOCKING: u16 = 1 << 9;
const FLUID: u16 = 1 << 10;
const AIR: u16 = 1 << 11;

#[derive(Clone, Debug)]
struct Prop {
    name: String,
    values: Vec<String>,
}

#[derive(Clone, Debug)]
struct BlockDef {
    min_state: i32,
    default_state: i32,
    attributes: u16,
    overrides: Box<[(i32, u16)]>,
    props: Vec<Prop>,
}

struct Table {
    by_name: HashMap<String, BlockDef>,
    stone: i32,
    air: i32,
    global_bits: u8,
}

fn load_table(gz: &[u8]) -> Table {
    let mut dec = GzDecoder::new(gz);
    let mut s = String::new();
    dec.read_to_string(&mut s)
        .expect("embedded block palette must be valid gzip text");
    let mut by_name = HashMap::new();
    let mut last_state = 0u32;
    let mut lines = s.lines();
    while let Some(line) = lines.next() {
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 7 {
            continue;
        }
        let nprops: usize = cols[6].parse().unwrap_or(0);
        let mut props = Vec::with_capacity(nprops);
        for _ in 0..nprops {
            let Some(pl) = lines.next() else { break };
            let parts: Vec<&str> = pl.split(':').collect();
            if parts.len() < 3 {
                continue;
            }
            let values = if parts.len() >= 4 {
                parts[3].split(',').map(|s| s.to_string()).collect()
            } else if parts[1] == "bool" {
                vec!["true".into(), "false".into()]
            } else {
                let n: usize = parts[2].parse().unwrap_or(0);
                (0..n).map(|i| i.to_string()).collect()
            };
            props.push(Prop {
                name: parts[0].to_string(),
                values,
            });
        }
        let min_state = cols[1].parse::<i32>().unwrap_or(0);
        let state_count: usize = props.iter().map(|prop| prop.values.len()).product();
        last_state =
            last_state.max((min_state as u32).saturating_add(state_count.saturating_sub(1) as u32));
        let attributes = cols
            .get(7)
            .and_then(|encoded| u16::from_str_radix(encoded, 16).ok())
            .unwrap_or_else(|| base_attributes(cols[0], cols[3], cols[4], cols[5] == "1"));
        let overrides = cols
            .get(8)
            .into_iter()
            .flat_map(|value| value.split(','))
            .filter_map(|pair| {
                let (offset, flags) = pair.split_once(':')?;
                Some((
                    i32::from_str_radix(offset, 16).ok()?,
                    u16::from_str_radix(flags, 16).ok()?,
                ))
            })
            .collect();
        by_name.insert(
            cols[0].to_string(),
            BlockDef {
                min_state,
                default_state: cols[2].parse().unwrap_or(0),
                attributes,
                overrides,
                props,
            },
        );
    }
    let air = by_name.get("air").map(|b| b.default_state).unwrap_or(0);
    let stone = by_name.get("stone").map(|b| b.default_state).unwrap_or(1);
    Table {
        by_name,
        stone,
        air,
        global_bits: ((u32::BITS - last_state.leading_zeros()) as u8).max(9),
    }
}

fn base_attributes(name: &str, emit: &str, filter: &str, transparent: bool) -> u16 {
    let emit = emit.parse::<u16>().unwrap_or(0).min(15);
    let filter = filter.parse::<u16>().unwrap_or(0).min(15);
    let air = matches!(name, "air" | "cave_air" | "void_air");
    let fluid = matches!(
        name,
        "water" | "lava" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass"
    );
    let blocks_motion =
        !transparent || fluid || matches!(name, "glass" | "ice" | "packed_ice" | "blue_ice");
    emit | filter << 4
        | if transparent { TRANSPARENT } else { 0 }
        | if blocks_motion { MOTION_BLOCKING } else { 0 }
        | if fluid { FLUID } else { 0 }
        | if air { AIR } else { 0 }
}

fn table(version: Version) -> &'static Table {
    macro_rules! embedded {
        ($release:literal) => {{
            static TABLE: OnceLock<Table> = OnceLock::new();
            TABLE.get_or_init(|| {
                load_table(include_bytes!(concat!(
                    "../resources/blocks/",
                    $release,
                    ".txt.gz"
                )))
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
        embedded!("1.20.4")
    } else if version.more_or_equal(Version::V1_20_2) {
        embedded!("1.20.2")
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
    } else if version.more_or_equal(Version::V1_13_2) {
        embedded!("1.13.2")
    } else {
        embedded!("1.13")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedBlock {
    pub state_id: i32,
    pub emit: u8,
    pub filter: u8,
    pub transparent: bool,
    pub motion_blocking: bool,
    pub has_fluid: bool,
    pub is_air: bool,
}

impl ResolvedBlock {
    fn from_attributes(state_id: i32, attributes: u16) -> Self {
        Self {
            state_id,
            emit: (attributes & 15) as u8,
            filter: ((attributes >> 4) & 15) as u8,
            transparent: attributes & TRANSPARENT != 0,
            motion_blocking: attributes & MOTION_BLOCKING != 0,
            has_fluid: attributes & FLUID != 0,
            is_air: attributes & AIR != 0,
        }
    }
}

pub fn resolve(raw: &str, version: Version) -> ResolvedBlock {
    let table = table(version);
    let (name, props) = parse_state(raw);
    let Some(def) = table.by_name.get(name) else {
        return ResolvedBlock::from_attributes(table.stone, MOTION_BLOCKING | (15 << 4));
    };
    let mut id = def.default_state;
    if !def.props.is_empty() && !props.is_empty() {
        let mut offset = 0i32;
        let mut stride = 1i32;
        for prop in def.props.iter().rev() {
            let raw_val = props.get(prop.name.as_str()).map(String::as_str);
            let idx = match raw_val {
                Some(v) => prop.values.iter().position(|x| x == v).unwrap_or(0) as i32,
                None => {
                    let def_idx = (def.default_state - def.min_state) / stride
                        % (prop.values.len().max(1) as i32);
                    def_idx.clamp(0, prop.values.len().saturating_sub(1) as i32)
                }
            };
            offset += idx * stride;
            stride *= prop.values.len().max(1) as i32;
        }
        id = def.min_state + offset;
    }
    let mut attributes = def
        .overrides
        .binary_search_by_key(&(id - def.min_state), |&(offset, _)| offset)
        .map_or(def.attributes, |index| def.overrides[index].1);
    if props
        .get("waterlogged")
        .is_some_and(|value| value == "true")
    {
        attributes |= MOTION_BLOCKING | FLUID;
    }
    ResolvedBlock::from_attributes(id, attributes)
}

pub fn air_id(version: Version) -> i32 {
    table(version).air
}

pub fn global_state_bits(version: Version) -> u8 {
    table(version).global_bits
}

/// Look up a block entity's exact wire ID when a release table is available.
pub fn block_entity_id(name: &str, version: Version) -> Option<i32> {
    if version != Version::V26_3 {
        return None;
    }
    static IDS: OnceLock<HashMap<String, i32>> = OnceLock::new();
    let ids = IDS.get_or_init(|| {
        crate::item_palette::read_id_table(include_bytes!(
            "../resources/block_entities/26.3.txt.gz"
        ))
    });
    ids.get(name.strip_prefix("minecraft:").unwrap_or(name))
        .copied()
}

fn parse_state(raw: &str) -> (&str, HashMap<String, String>) {
    let raw = raw.trim().trim_start_matches("minecraft:");
    let (name, rest) = match raw.split_once('[') {
        Some((n, r)) => (n, r.trim_end_matches(']')),
        None => return (raw, HashMap::new()),
    };
    let mut props = HashMap::new();
    for part in rest.split(',') {
        if let Some((k, v)) = part.split_once('=') {
            props.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    (name, props)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_is_zero() {
        assert_eq!(resolve("minecraft:air", Version::V1_21_4).state_id, 0);
        assert!(resolve("minecraft:air", Version::V1_21_4).transparent);
    }

    #[test]
    fn unknown_falls_back_to_stone() {
        let r = resolve("minecraft:not_a_real_block", Version::V1_21_4);
        assert!(r.state_id > 0);
        assert!(!r.transparent);
    }

    #[test]
    fn v26_3_uses_release_block_and_block_entity_ids() {
        assert_eq!(
            resolve("minecraft:poplar_planks", Version::V26_3).state_id,
            27
        );
        assert_eq!(block_entity_id("minecraft:sign", Version::V26_3), Some(7));
        assert_eq!(
            block_entity_id("minecraft:hanging_sign", Version::V26_3),
            Some(8)
        );
        assert_eq!(block_entity_id("minecraft:chest", Version::V26_3), Some(1));
    }

    #[test]
    fn v26_3_resolves_light_from_block_state() {
        assert_eq!(resolve("redstone_lamp[lit=true]", Version::V26_3).emit, 15);
        assert_eq!(resolve("redstone_lamp[lit=false]", Version::V26_3).emit, 0);
        assert!(resolve("water", Version::V26_3).has_fluid);
    }
}
