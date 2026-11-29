// SPDX-License-Identifier: GPL-3.0-only

//! Versioned inventory-slot encoding (legacy NBT, then 1.20.5+ components).

use hollow_protocol::ByteMessage;
use hollow_protocol::registry::Version;
use hollow_text::Component;
use hollow_world::{item_id, legacy_item};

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
        let (id, dmg) = legacy_item(&key);
        buf.write_i16(id);
        if id < 0 {
            return;
        }
        buf.write_i8(count);
        buf.write_i16(dmg);
        write_display_nbt(buf, version, name, lore, ph);
        return;
    }
    let id = item_id(&key, version);
    if version.more_or_equal(Version::V1_20_5) {
        write_structured_slot(buf, version, id, count as i32, name, lore, ph);
        return;
    }
    if version.less(Version::V1_13_2) {
        buf.write_i16(id as i16);
    } else {
        buf.write_bool(true);
        buf.write_var_int(id);
    }
    buf.write_i8(count);
    write_display_nbt(buf, version, name, lore, ph);
}

pub fn write_empty_slot(buf: &mut ByteMessage, version: Version) {
    if version.less(Version::V1_13_2) {
        buf.write_i16(-1);
    } else if version.more_or_equal(Version::V1_20_5) {
        buf.write_var_int(0);
    } else {
        buf.write_bool(false);
    }
}

/// One 1.20.5+ item with its default components.
pub(crate) fn write_plain_slot(buf: &mut ByteMessage, item_id: i32) {
    buf.write_var_int(1);
    buf.write_var_int(item_id);
    buf.write_var_int(0); // added components
    buf.write_var_int(0); // removed components
}

/// `custom_name` and `lore` protocol IDs in `minecraft:data_component_type`.
pub fn name_lore_component_ids(version: Version) -> (i32, i32) {
    if version.more_or_equal(Version::V1_21_11) {
        (6, 11)
    } else if version.more_or_equal(Version::V1_21_2) {
        (5, 8)
    } else {
        (5, 7)
    }
}

fn write_structured_slot(
    buf: &mut ByteMessage,
    version: Version,
    id: i32,
    count: i32,
    name: &str,
    lore: &[String],
    ph: &Placeholders,
) {
    let name_applied = ph.apply(name);
    let has_name = !name_applied.trim().is_empty();
    let lore_applied: Vec<String> = lore
        .iter()
        .map(|l| ph.apply(l))
        .filter(|l| !l.is_empty())
        .collect();
    let add = i32::from(has_name) + i32::from(!lore_applied.is_empty());
    buf.write_var_int(count);
    buf.write_var_int(id);
    buf.write_var_int(add);
    buf.write_var_int(0); // components to remove
    let (name_id, lore_id) = name_lore_component_ids(version);
    if has_name {
        buf.write_var_int(name_id);
        hollow_text::write_component(buf, &hollow_text::parse(&name_applied), version);
    }
    if !lore_applied.is_empty() {
        buf.write_var_int(lore_id);
        buf.write_var_int(lore_applied.len() as i32);
        for line in &lore_applied {
            hollow_text::write_component(buf, &hollow_text::parse(line), version);
        }
    }
}

fn write_display_nbt(
    buf: &mut ByteMessage,
    version: Version,
    name: &str,
    lore: &[String],
    ph: &Placeholders,
) {
    use crab_nbt::{NbtCompound, NbtTag};
    let mut display = NbtCompound::new();
    let name_val = if version.less(Version::V1_13) {
        component_legacy(&ph.apply(name))
    } else {
        component_json(&ph.apply(name), version)
    };
    display
        .child_tags
        .push(("Name".into(), NbtTag::String(name_val)));
    if !lore.is_empty() {
        let lines: Vec<NbtTag> = lore
            .iter()
            .map(|l| {
                let s = if version.less(Version::V1_14) {
                    component_legacy(&ph.apply(l))
                } else {
                    component_json(&ph.apply(l), version)
                };
                NbtTag::String(s)
            })
            .collect();
        display
            .child_tags
            .push(("Lore".into(), NbtTag::List(lines)));
    }
    let mut root = NbtCompound::new();
    root.child_tags
        .push(("display".into(), NbtTag::Compound(display)));
    if version.less(Version::V1_8) {
        use flate2::{Compression, write::GzEncoder};
        use std::io::Write as _;
        let mut raw = ByteMessage::new();
        raw.write_compound_tag(&root, version);
        let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
        if gz.write_all(raw.as_read_slice()).is_ok()
            && let Ok(compressed) = gz.finish()
            && compressed.len() <= i16::MAX as usize
        {
            buf.write_i16(compressed.len() as i16);
            buf.write_bytes(&compressed);
        } else {
            buf.write_i16(-1);
        }
        return;
    }
    buf.write_compound_tag(&root, version);
}

fn component_legacy(text: &str) -> String {
    let c: Component = hollow_text::parse(text);
    hollow_text::legacy::serialize_section(&c)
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

#[cfg(test)]
mod tests {
    use super::*;
    use hollow_protocol::ByteMessage;

    fn empty_ph() -> Placeholders {
        Placeholders::default()
    }

    #[test]
    fn empty_legacy_is_minus_one() {
        let mut buf = ByteMessage::new();
        write_empty_slot(&mut buf, Version::V1_8);
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        assert_eq!(r.read_i16().unwrap(), -1);
    }

    #[test]
    fn early_flattened_slots_use_short_ids_without_damage() {
        let mut buf = ByteMessage::new();
        write_empty_slot(&mut buf, Version::V1_13_1);
        assert_eq!(buf.as_read_slice(), &[0xFF, 0xFF]);

        let mut buf = ByteMessage::new();
        write_named_slot(&mut buf, Version::V1_13, "stone", 4, "", &[], &empty_ph());
        assert_eq!(buf.read_i16().unwrap(), 1, "flattened stone ID");
        assert_eq!(buf.read_u8().unwrap(), 4, "stack count");
        assert_eq!(
            buf.read_u8().unwrap(),
            10,
            "NBT compound, with no damage field"
        );
    }

    #[test]
    fn empty_modern_is_false() {
        let mut buf = ByteMessage::new();
        write_empty_slot(&mut buf, Version::V1_16_4);
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        assert!(!r.read_bool().unwrap());
    }

    #[test]
    fn structured_1_20_5_writes_custom_name() {
        let mut buf = ByteMessage::new();
        write_named_slot(
            &mut buf,
            Version::V1_20_5,
            "compass",
            1,
            "<green>Menu",
            &[],
            &empty_ph(),
        );
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        assert_eq!(r.read_var_int().unwrap(), 1); // count
        assert!(r.read_var_int().unwrap() > 0); // item id
        assert_eq!(r.read_var_int().unwrap(), 1); // one component
        assert_eq!(r.read_var_int().unwrap(), 0); // no components removed
        assert_eq!(r.read_var_int().unwrap(), 5); // custom_name
    }

    #[test]
    fn structured_1_21_4_lore_id_is_8() {
        let mut buf = ByteMessage::new();
        write_named_slot(
            &mut buf,
            Version::V1_21_4,
            "paper",
            1,
            "",
            &["<gray>Click".into()],
            &empty_ph(),
        );
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        assert_eq!(r.read_var_int().unwrap(), 1);
        assert!(r.read_var_int().unwrap() > 0);
        assert_eq!(r.read_var_int().unwrap(), 1);
        assert_eq!(r.read_var_int().unwrap(), 0);
        assert_eq!(r.read_var_int().unwrap(), 8); // lore after item_model
        assert_eq!(r.read_var_int().unwrap(), 1); // one lore line
    }

    #[test]
    fn structured_lore_uses_the_latest_component_registry() {
        for version in [Version::V1_21_11, Version::V26_3] {
            let mut buf = ByteMessage::new();
            write_named_slot(
                &mut buf,
                version,
                "paper",
                1,
                "",
                &["Click".into()],
                &empty_ph(),
            );
            assert_eq!(buf.read_var_int().unwrap(), 1); // stack count
            assert!(buf.read_var_int().unwrap() > 0); // item ID
            assert_eq!(buf.read_var_int().unwrap(), 1); // added
            assert_eq!(buf.read_var_int().unwrap(), 0); // removed
            assert_eq!(buf.read_var_int().unwrap(), 11); // lore
        }
    }

    #[test]
    fn name_and_lore_together_add_two_components() {
        let mut buf = ByteMessage::new();
        write_named_slot(
            &mut buf,
            Version::V1_21_4,
            "compass",
            1,
            "Hi",
            &["Lo".into()],
            &empty_ph(),
        );
        let mut r = ByteMessage::from_bytes(&buf.to_byte_array());
        r.read_var_int().unwrap();
        r.read_var_int().unwrap();
        assert_eq!(r.read_var_int().unwrap(), 2);
        assert_eq!(r.read_var_int().unwrap(), 0);
    }
}
