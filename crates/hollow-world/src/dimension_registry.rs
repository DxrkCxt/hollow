// SPDX-License-Identifier: GPL-3.0-only

//! Embedded dimension codecs and synchronized registry data by protocol version.

use std::sync::{Arc, OnceLock};

use crab_nbt::{NbtCompound, NbtTag};

use crate::dimension::Dimension;
use hollow_data::NamespacedKey;
use hollow_protocol::ByteMessage;
use hollow_protocol::metadata_writer::MetadataWriter;
use hollow_protocol::nbt::read_gzip_compound;
use hollow_protocol::registry::Version;

pub struct DimensionRegistry {
    codec_1_16: LazyNbt,
    codec_1_16_2: LazyNbt,
    codec_1_17: LazyNbt,
    codec_1_18_2: LazyNbt,
    codec_1_19: LazyNbt,
    codec_1_19_1: LazyNbt,
    codec_1_19_4: LazyNbt,
    codec_1_20: LazyNbt,
    codec_1_20_5: LazyNbt,
    codec_1_21: LazyNbt,
    codec_1_21_2: LazyNbt,
    codec_1_21_4: LazyNbt,
    codec_1_21_5: LazyNbt,
    codec_1_21_6: LazyNbt,
    codec_1_21_7: LazyNbt,
    codec_1_21_9: LazyNbt,
    codec_1_21_11: LazyNbt,
    codec_26_1: LazyNbt,
    codec_26_2: LazyNbt,
    codec_26_3: LazyNbt,

    tags_1_20_5: LazyNbt,
    tags_1_21: LazyNbt,
    tags_1_21_2: LazyNbt,
    tags_1_21_4: LazyNbt,
    tags_1_21_5: LazyNbt,
    tags_1_21_6: LazyNbt,
    tags_1_21_7: LazyNbt,
    tags_1_21_9: LazyNbt,
    tags_1_21_11: LazyNbt,
    tags_26_1: LazyNbt,
    tags_26_2: LazyNbt,
    tags_26_3: LazyNbt,
}

struct LazyNbt {
    bytes: &'static [u8],
    loaded: OnceLock<Arc<NbtCompound>>,
}

impl LazyNbt {
    const fn new(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            loaded: OnceLock::new(),
        }
    }

    fn get(&self) -> &Arc<NbtCompound> {
        self.loaded
            .get_or_init(|| Arc::new(read_gzip_compound(self.bytes)))
    }
}

impl DimensionRegistry {
    /// Create a registry that decodes each embedded resource on first access.
    pub fn load() -> DimensionRegistry {
        DimensionRegistry {
            codec_1_16: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_16.nbt")),
            codec_1_16_2: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_16_2.nbt")),
            codec_1_17: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_17.nbt")),
            codec_1_18_2: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_18_2.nbt")),
            codec_1_19: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_19.nbt")),
            codec_1_19_1: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_19_1.nbt")),
            codec_1_19_4: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_19_4.nbt")),
            codec_1_20: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_20.nbt")),
            codec_1_20_5: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_20_5.nbt")),
            codec_1_21: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21.nbt")),
            codec_1_21_2: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_2.nbt")),
            codec_1_21_4: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_4.nbt")),
            codec_1_21_5: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_5.nbt")),
            codec_1_21_6: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_6.nbt")),
            codec_1_21_7: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_7.nbt")),
            codec_1_21_9: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_9.nbt")),
            codec_1_21_11: LazyNbt::new(include_bytes!("../resources/dimension/codec_1_21_11.nbt")),
            codec_26_1: LazyNbt::new(include_bytes!("../resources/dimension/codec_26_1.nbt")),
            // Rebuilt from the official 26.2 client datapack (`tools/gen_26_2_codec.py`).
            codec_26_2: LazyNbt::new(include_bytes!("../resources/dimension/codec_26_2.nbt")),
            codec_26_3: LazyNbt::new(include_bytes!("../resources/dimension/codec_26_3.nbt")),

            tags_1_20_5: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_20_5.nbt")),
            tags_1_21: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21.nbt")),
            tags_1_21_2: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_2.nbt")),
            tags_1_21_4: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_4.nbt")),
            tags_1_21_5: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_5.nbt")),
            tags_1_21_6: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_6.nbt")),
            tags_1_21_7: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_7.nbt")),
            tags_1_21_9: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_9.nbt")),
            tags_1_21_11: LazyNbt::new(include_bytes!("../resources/dimension/tags_1_21_11.nbt")),
            tags_26_1: LazyNbt::new(include_bytes!("../resources/dimension/tags_26_1.nbt")),
            tags_26_2: LazyNbt::new(include_bytes!("../resources/dimension/tags_26_2.nbt")),
            tags_26_3: LazyNbt::new(include_bytes!("../resources/dimension/tags_26_3.nbt")),
        }
    }

    /// Port of getRegistryByVersion: pick the right codec compound for the version.
    fn get_registry_by_version(&self, version: Version) -> &Arc<NbtCompound> {
        let codec = if version.more_or_equal(Version::V26_3) {
            &self.codec_26_3
        } else if version.more_or_equal(Version::V26_2) {
            &self.codec_26_2
        } else if version.more_or_equal(Version::V26_1) {
            &self.codec_26_1
        } else if version.more_or_equal(Version::V1_21_11) {
            &self.codec_1_21_11
        } else if version == Version::V1_21_9 {
            &self.codec_1_21_9
        } else if version == Version::V1_21_7 {
            &self.codec_1_21_7
        } else if version == Version::V1_21_6 {
            &self.codec_1_21_6
        } else if version == Version::V1_21_5 {
            &self.codec_1_21_5
        } else if version == Version::V1_21_4 {
            &self.codec_1_21_4
        } else if version == Version::V1_21_2 {
            &self.codec_1_21_2
        } else if version == Version::V1_21 {
            &self.codec_1_21
        } else if version == Version::V1_20_5 {
            &self.codec_1_20_5
        } else if version.more_or_equal(Version::V1_20) {
            &self.codec_1_20
        } else if version == Version::V1_19_4 {
            &self.codec_1_19_4
        } else if version.more_or_equal(Version::V1_19_1) {
            &self.codec_1_19_1
        } else if version == Version::V1_19 {
            &self.codec_1_19
        } else if version == Version::V1_18_2 {
            &self.codec_1_18_2
        } else if version.more_or_equal(Version::V1_17) {
            &self.codec_1_17
        } else if version.more_or_equal(Version::V1_16_2) {
            &self.codec_1_16_2
        } else {
            &self.codec_1_16
        };
        codec.get()
    }

    /// findDimension: modern (`element`) then legacy fallback, defaulting to the first.
    ///
    /// Port of Java findDimension: tries the modern path (reads "id" and "element" compound)
    /// first, then falls back to the legacy path (uses list index as id, reads "height"
    /// directly from the dimension tag). Returns the first dimension if none match.
    pub fn find_dimension(&self, version: Version, key: &NamespacedKey) -> Option<Dimension> {
        let codec = self.get_registry_by_version(version);
        let key_str = key.to_string();

        // Modern path: dimension has an "element" sub-compound with the height.
        let modern = Self::find_default_dimension(codec, |_index, dimension_tag| {
            let name = dimension_tag.get_string("name")?;
            if name != &key_str {
                return None;
            }
            let element_tag = dimension_tag.get_compound("element")?;
            let id = dimension_tag.get_int("id").unwrap_or(0);
            let height = element_tag.get_int("height").unwrap_or(0);
            Some(Dimension {
                key: key.clone(),
                id,
                height,
                codec: Arc::clone(codec),
                default_codec: element_tag.clone(),
            })
        });

        if modern.is_some() {
            return modern;
        }

        // Legacy path: list index is the id, height lives directly in the dimension tag.
        Self::find_default_dimension(codec, |index, dimension_tag| {
            let name = dimension_tag.get_string("name")?;
            if name != &key_str {
                return None;
            }
            let height = dimension_tag.get_int("height").unwrap_or(0);
            Some(Dimension {
                key: key.clone(),
                id: index as i32,
                height,
                codec: Arc::clone(codec),
                default_codec: dimension_tag.clone(),
            })
        })
    }

    /// Port of findDefaultDimension: extract the dimension list from the codec, iterate it,
    /// apply `f`, and if nothing matched return the result for index 0 (always Some for modern
    /// path once an element is present, so we still call `f` on index 0 for the default).
    ///
    /// Returns `None` only when the list is empty or `f` never returns `Some`.
    fn find_default_dimension<F>(codec: &NbtCompound, f: F) -> Option<Dimension>
    where
        F: Fn(usize, &NbtCompound) -> Option<Dimension>,
    {
        // Modern codecs: "minecraft:dimension_type" is a Compound with a "value" list.
        // Legacy codecs: "dimension" is a list directly.
        let dimensions: &Vec<NbtTag> = match codec.get("minecraft:dimension_type") {
            Some(NbtTag::Compound(dim_type_compound)) => dim_type_compound.get_list("value")?,
            _ => codec.get_list("dimension")?,
        };

        // Try each entry in order.
        for (i, tag) in dimensions.iter().enumerate() {
            if let NbtTag::Compound(dimension_tag) = tag
                && let Some(result) = f(i, dimension_tag)
            {
                return Some(result);
            }
        }

        // Default: apply f to the first entry.
        if let Some(NbtTag::Compound(first)) = dimensions.first() {
            return f(0, first);
        }

        None
    }

    /// Network id of a biome in the version's `worldgen/biome` registry list.
    /// That list order is what Registry Data assigns, so chunks must use it.
    pub fn biome_protocol_id(&self, version: Version, name: &str) -> Option<i32> {
        let codec = self.get_registry_by_version(version);
        let NbtTag::Compound(compound) = codec.get("minecraft:worldgen/biome")? else {
            return None;
        };
        let values = compound.get_list("value")?;
        values.iter().enumerate().find_map(|(i, tag)| {
            let NbtTag::Compound(entry) = tag else {
                return None;
            };
            let n = entry.get_string("name")?;
            (n == name).then_some(i as i32)
        })
    }

    /// The 1.20 codec used by PacketRegistryData for 1.20.2-1.20.3.
    pub fn codec_1_20(&self) -> &NbtCompound {
        self.codec_1_20.get().as_ref()
    }

    /// Registry Data writers for one version using the split registries format.
    /// Set `include_nbt` to false when the client selected the known pack.
    pub fn create_registries_for_version(
        &self,
        version: Version,
        include_nbt: bool,
    ) -> Vec<MetadataWriter> {
        if version.less(Version::V1_20_5) {
            return Vec::new();
        }
        Self::create_registries(
            self.get_registry_by_version(version),
            version,
            include_nbt,
            false,
        )
    }

    /// Minimal Registry Data writers for `connection.compactJoin` mode (1.20.5+).
    /// Keeps all vanilla-required registries (dimensions, biomes, damage types,
    /// chat types, mob variants, dialogs, timelines) while skipping heavy optional
    /// gameplay registries (enchantments, trim patterns/materials, banner patterns,
    /// jukebox songs, instruments).
    pub fn create_compact_registries_for_version(
        &self,
        version: Version,
        include_nbt: bool,
    ) -> Vec<MetadataWriter> {
        if version.less(Version::V1_20_5) {
            return Vec::new();
        }
        Self::create_registries(
            self.get_registry_by_version(version),
            version,
            include_nbt,
            true,
        )
    }

    /// Iterate top-level codec entries. Each is a registry type whose value is a
    /// compound with a `value` list. One MetadataWriter is produced per registry.
    fn create_registries(
        codec: &Arc<NbtCompound>,
        version: Version,
        include_nbt: bool,
        compact: bool,
    ) -> Vec<MetadataWriter> {
        let mut writers: Vec<MetadataWriter> = Vec::new();

        for (index, (registry_type, tag)) in codec.child_tags.iter().enumerate() {
            // Known-pack load of this registry fails on 26.2: datapack JSON
            // references item tags (`#minecraft:sulfur_cube_archetype/…`) that
            // the network codec cannot resolve. An unlisted registry is simply
            // absent; no default item component requires it at join.
            if registry_type == "minecraft:sulfur_cube_archetype" && version == Version::V26_2 {
                continue;
            }
            if compact && is_optional_limbo_registry(registry_type) {
                continue;
            }
            let NbtTag::Compound(compound_registry) = tag else {
                continue;
            };
            if compound_registry.get_list("value").is_none() {
                continue;
            }

            writers.push(Self::create_metadata_codec(
                Arc::clone(codec),
                index,
                include_nbt,
            ));
        }

        writers
    }

    /// Writes the registry type and every entry. When `include_nbt` is false the
    /// client loads each listed entry from the selected known pack.
    fn create_metadata_codec(
        codec: Arc<NbtCompound>,
        registry_index: usize,
        include_nbt: bool,
    ) -> MetadataWriter {
        Box::new(move |msg, version| {
            let (registry_type, NbtTag::Compound(registry)) = &codec.child_tags[registry_index]
            else {
                unreachable!("registry writer selects a compound from the immutable codec");
            };
            let values = registry
                .get_list("value")
                .expect("registry writer selects a codec entry with a value list");
            msg.write_string(registry_type);
            msg.write_var_int(values.len() as i32);

            for entry in values {
                let entry_tag = match entry {
                    NbtTag::Compound(c) => c,
                    _ => continue,
                };

                let name = entry_tag
                    .get_string("name")
                    .map(|s| s.as_str())
                    .unwrap_or("");
                msg.write_string(name);

                let required_with_core =
                    matches!(entry_tag.get("required_with_core"), Some(NbtTag::Byte(1)));
                if !include_nbt && !required_with_core {
                    msg.write_bool(false);
                } else if let Some(NbtTag::ByteArray(element)) = entry_tag.get("network_element") {
                    msg.write_bool(true);
                    msg.write_bytes(element);
                } else if let Some(NbtTag::Compound(element)) = entry_tag.get("element") {
                    msg.write_bool(true);
                    msg.write_compound_tag(element, version);
                } else {
                    msg.write_bool(false);
                }
            }
        })
    }

    /// Write synchronized tags from the embedded data in registry and name order.
    pub fn write_update_tags(&self, version: Version, buf: &mut ByteMessage) {
        self.write_update_tags_inner(version, buf, false);
    }

    /// Write minimal synchronized tags for `connection.compactJoin` (`minecraft:dialog`
    /// and `minecraft:timeline` only on 1.21.6+, matching vanilla limbo requirements).
    pub fn write_compact_update_tags(&self, version: Version, buf: &mut ByteMessage) {
        self.write_update_tags_inner(version, buf, true);
    }

    fn write_update_tags_inner(&self, version: Version, buf: &mut ByteMessage, compact: bool) {
        let tags = if version.more_or_equal(Version::V26_3) {
            &self.tags_26_3
        } else if version.more_or_equal(Version::V26_2) {
            &self.tags_26_2
        } else if version.more_or_equal(Version::V26_1) {
            &self.tags_26_1
        } else if version.more_or_equal(Version::V1_21_11) {
            &self.tags_1_21_11
        } else if version == Version::V1_21_9 {
            &self.tags_1_21_9
        } else if version == Version::V1_21_7 {
            &self.tags_1_21_7
        } else if version == Version::V1_21_6 {
            &self.tags_1_21_6
        } else if version == Version::V1_21_5 {
            &self.tags_1_21_5
        } else if version == Version::V1_21_4 {
            &self.tags_1_21_4
        } else if version == Version::V1_21_2 {
            &self.tags_1_21_2
        } else if version == Version::V1_21 {
            &self.tags_1_21
        } else {
            // Default for all versions < 1.21 (but >= 1.20.5, since tags only apply there)
            &self.tags_1_20_5
        };

        let tags = tags.get();
        let mut registries: Vec<_> = tags
            .child_tags
            .iter()
            .filter_map(|(name, tag)| match tag {
                NbtTag::Compound(tag)
                    if !compact
                        || matches!(name.as_str(), "minecraft:dialog" | "minecraft:timeline") =>
                {
                    Some((name.as_str(), Some(tag)))
                }
                _ => None,
            })
            .collect();
        if (compact && version.more_or_equal(Version::V1_21_6))
            || (version.more_or_equal(Version::V1_21_11) && version.less(Version::V26_3))
        {
            for name in ["minecraft:dialog", "minecraft:timeline"] {
                if !registries.iter().any(|(key, _)| *key == name) {
                    registries.push((name, None));
                }
            }
        }
        registries.sort_unstable_by_key(|(name, _)| *name);
        buf.write_var_int(registries.len() as i32);
        let mut entries = Vec::new();
        for (registry, tags) in registries {
            buf.write_string(registry);
            let Some(tags) = tags else {
                buf.write_var_int(0);
                continue;
            };
            entries.extend(tags.child_tags.iter().filter_map(|(key, value)| {
                matches!(value, NbtTag::IntArray(_) | NbtTag::List(_))
                    .then_some((key.as_str(), value))
            }));
            entries.sort_unstable_by_key(|(name, _)| *name);
            buf.write_var_int(entries.len() as i32);
            for (name, value) in entries.drain(..) {
                buf.write_string(name);
                match value {
                    NbtTag::IntArray(ids) => {
                        buf.write_var_int(ids.len() as i32);
                        for &id in ids {
                            buf.write_var_int(id);
                        }
                    }
                    NbtTag::List(ids) => {
                        let int_ids = || {
                            ids.iter().filter_map(|tag| match tag {
                                NbtTag::Int(id) => Some(*id),
                                _ => None,
                            })
                        };
                        buf.write_var_int(int_ids().count() as i32);
                        for id in int_ids() {
                            buf.write_var_int(id);
                        }
                    }
                    _ => unreachable!("selected only integer tag values"),
                }
            }
        }
    }
}

fn is_optional_limbo_registry(registry_type: &str) -> bool {
    matches!(
        registry_type,
        "minecraft:banner_pattern"
            | "minecraft:enchantment"
            | "minecraft:enchantment_provider"
            | "minecraft:instrument"
            | "minecraft:jukebox_song"
            | "minecraft:test_environment"
            | "minecraft:test_instance"
            | "minecraft:trim_material"
            | "minecraft:trim_pattern"
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn read_update_tags(
        registry: &DimensionRegistry,
        version: Version,
    ) -> HashMap<String, HashMap<String, Vec<i32>>> {
        let mut buf = ByteMessage::new();
        registry.write_update_tags(version, &mut buf);
        let mut buf = ByteMessage::from_bytes(&buf.to_byte_array());
        let tags = (0..buf.read_var_int().unwrap())
            .map(|_| {
                let registry = buf.read_string().unwrap();
                let entries = (0..buf.read_var_int().unwrap())
                    .map(|_| {
                        let tag = buf.read_string().unwrap();
                        let ids = (0..buf.read_var_int().unwrap())
                            .map(|_| buf.read_var_int().unwrap())
                            .collect();
                        (tag, ids)
                    })
                    .collect();
                (registry, entries)
            })
            .collect();
        assert_eq!(buf.readable_bytes(), 0);
        tags
    }

    /// Built-in registries appear in Update Tags but are not synchronized as
    /// Registry Data (the client already has them).
    const BUILTIN_TAG_REGISTRIES: &[&str] = &[
        "minecraft:block",
        "minecraft:entity_type",
        "minecraft:fluid",
        "minecraft:game_event",
        "minecraft:item",
        "minecraft:point_of_interest_type",
        "minecraft:potion",
    ];

    fn codec_keys(reg: &DimensionRegistry, version: Version) -> Vec<String> {
        let codec = reg.get_registry_by_version(version);
        let mut keys: Vec<String> = codec.child_tags.iter().map(|(k, _)| k.clone()).collect();
        keys.sort();
        keys
    }

    fn registry_entry_names(
        reg: &DimensionRegistry,
        version: Version,
        registry: &str,
    ) -> Vec<String> {
        let codec = reg.get_registry_by_version(version);
        let Some(NbtTag::Compound(compound)) = codec.get(registry) else {
            return Vec::new();
        };
        let Some(values) = compound.get_list("value") else {
            return Vec::new();
        };
        let mut names: Vec<String> = values
            .iter()
            .filter_map(|tag| match tag {
                NbtTag::Compound(c) => c.get_string("name").cloned(),
                _ => None,
            })
            .collect();
        names.sort();
        names
    }

    fn registry_entries(
        reg: &DimensionRegistry,
        version: Version,
        registry: &str,
    ) -> Vec<(i32, String)> {
        let codec = reg.get_registry_by_version(version);
        let Some(NbtTag::Compound(compound)) = codec.get(registry) else {
            return Vec::new();
        };
        let Some(values) = compound.get_list("value") else {
            return Vec::new();
        };
        values
            .iter()
            .enumerate()
            .filter_map(|(i, tag)| {
                let NbtTag::Compound(c) = tag else {
                    return None;
                };
                let name = c.get_string("name")?.clone();
                let id = c.get_int("id").unwrap_or(i as i32);
                Some((id, name))
            })
            .collect()
    }

    #[test]
    fn loads_only_the_resources_used_by_the_selected_version() {
        let registry = DimensionRegistry::load();
        assert!(registry.codec_26_2.loaded.get().is_none());
        assert!(registry.tags_26_2.loaded.get().is_none());

        assert!(
            registry
                .biome_protocol_id(Version::V26_2, "minecraft:plains")
                .is_some()
        );
        assert!(registry.codec_26_2.loaded.get().is_some());
        assert!(registry.codec_1_20.loaded.get().is_none());
        assert!(registry.tags_26_2.loaded.get().is_none());

        registry.write_update_tags(Version::V26_2, &mut ByteMessage::new());
        assert!(registry.tags_26_2.loaded.get().is_some());
        assert!(registry.tags_26_1.loaded.get().is_none());
    }

    #[test]
    fn versions_from_the_same_codec_share_the_compound() {
        use crate::dimension_type::DimensionType;
        let registry = DimensionRegistry::load();
        let dimension = DimensionType::TheEnd.create_versioned_dimension(&registry);
        assert!(std::ptr::eq(
            dimension.codec(Version::V1_20),
            dimension.codec(Version::V1_20_2),
        ));
    }

    #[test]
    fn v26_2_the_end_is_256_tall() {
        use crate::dimension_type::DimensionType;
        let reg = DimensionRegistry::load();
        let dim = DimensionType::TheEnd.create_versioned_dimension(&reg);
        assert_eq!(dim.height(Version::V26_2), 256);
        let id = dim.id(Version::V26_2);
        assert!(
            (0..8).contains(&id),
            "the_end dimension type id {id} is out of range"
        );
    }

    #[test]
    fn v26_2_dimension_type_network_ids_match_list_order() {
        let reg = DimensionRegistry::load();
        let entries = registry_entries(&reg, Version::V26_2, "minecraft:dimension_type");
        assert!(!entries.is_empty(), "no dimension_type entries");
        for (i, (id, name)) in entries.iter().enumerate() {
            assert_eq!(
                *id, i as i32,
                "dimension_type[{i}] {name} has nbt id {id}, network id is list index"
            );
        }
        let end = entries
            .iter()
            .find(|(_, n)| n == "minecraft:the_end")
            .expect("the_end missing");
        assert_eq!(end.0, 2, "entries={entries:?}");
    }

    #[test]
    fn v26_2_plains_biome_network_id() {
        let reg = DimensionRegistry::load();
        let entries = registry_entries(&reg, Version::V26_2, "minecraft:worldgen/biome");
        let plains = entries
            .iter()
            .enumerate()
            .find(|(_, (_, n))| n == "minecraft:plains");
        assert!(
            plains.is_some(),
            "plains missing from {} biomes: {:?}",
            entries.len(),
            entries.iter().take(8).collect::<Vec<_>>()
        );
        let (index, (nbt_id, _)) = plains.unwrap();
        assert_eq!(
            index,
            *nbt_id as usize,
            "plains list index {index} != nbt id {nbt_id}; first={:?}",
            &entries[..entries.len().min(8)]
        );
        assert_eq!(index, 40, "26.2 codec lists plains at {index}");
        assert_eq!(
            reg.biome_protocol_id(Version::V26_2, "minecraft:plains"),
            Some(40)
        );
    }

    #[test]
    fn codec_26_2_includes_release_additions() {
        let reg = DimensionRegistry::load();
        let songs = registry_entry_names(&reg, Version::V26_2, "minecraft:jukebox_song");
        assert!(
            songs.iter().any(|n| n == "minecraft:bounce"),
            "jukebox_song={songs:?}"
        );
        let damage = registry_entry_names(&reg, Version::V26_2, "minecraft:damage_type");
        assert!(
            damage.iter().any(|n| n == "minecraft:sulfur_cube_hot"),
            "damage_type={damage:?}"
        );
        let biomes = registry_entry_names(&reg, Version::V26_2, "minecraft:worldgen/biome");
        assert!(
            biomes.iter().any(|n| n == "minecraft:sulfur_caves"),
            "biomes={biomes:?}"
        );
        let cubes = registry_entry_names(&reg, Version::V26_2, "minecraft:sulfur_cube_archetype");
        assert_eq!(cubes.len(), 12, "{cubes:?}");
    }

    fn encoded_registry_ids(writers: &[MetadataWriter], version: Version) -> Vec<String> {
        writers
            .iter()
            .map(|writer| {
                let mut msg = ByteMessage::new();
                writer(&mut msg, version);
                let bytes = msg.to_byte_array();
                // Identifier is a VarInt-prefixed UTF-8 string; registry ids are short.
                let len = bytes.first().copied().unwrap_or(0) as usize;
                String::from_utf8_lossy(&bytes[1..1 + len]).into_owned()
            })
            .collect()
    }

    #[test]
    fn codec_26_2_includes_painting_variant() {
        let reg = DimensionRegistry::load();
        let keys = codec_keys(&reg, Version::V26_2);
        assert!(
            keys.iter().any(|k| k == "minecraft:painting_variant"),
            "codec_26_2 keys={keys:?}"
        );
    }

    #[test]
    fn synced_tag_registries_exist_in_26_2_codec() {
        let reg = DimensionRegistry::load();
        let codec = codec_keys(&reg, Version::V26_2);
        let tags = read_update_tags(&reg, Version::V26_2);
        let missing: Vec<&String> = tags
            .keys()
            .filter(|k| !BUILTIN_TAG_REGISTRIES.contains(&k.as_str()) && !codec.contains(k))
            .collect();
        assert!(
            missing.is_empty(),
            "Update Tags mention synchronized registries missing from codec_26_2: {missing:?}"
        );
    }

    #[test]
    fn protocol_767_known_core_keeps_all_registry_ids_and_tags() {
        let registry = DimensionRegistry::load();
        let version = Version::V1_21;
        let writers = registry.create_registries_for_version(version, false);
        assert_eq!(writers.len(), 11);
        let mut total = 0;
        for writer in writers {
            let mut message = ByteMessage::new();
            writer(&mut message, version);
            let name = message.read_string().unwrap();
            let entries = registry_entries(&registry, version, &name);
            assert_eq!(message.read_var_int().unwrap(), entries.len() as i32);
            for (index, (id, entry)) in entries.into_iter().enumerate() {
                assert_eq!(id, index as i32);
                assert_eq!(message.read_string().unwrap(), entry);
                assert!(!message.read_bool().unwrap());
                total += 1;
            }
            assert_eq!(message.readable_bytes(), 0);
        }
        assert_eq!(total, 313);

        let tags = read_update_tags(&registry, version);
        assert_eq!(tags.len(), 13);
        assert_eq!(tags.values().map(HashMap::len).sum::<usize>(), 514);
    }

    #[test]
    fn v26_2_registry_packets_list_painting_variant() {
        let reg = DimensionRegistry::load();
        for (label, include_nbt) in [("full", true), ("known-pack", false)] {
            let list = reg.create_registries_for_version(Version::V26_2, include_nbt);
            let ids = encoded_registry_ids(&list, Version::V26_2);
            assert!(
                ids.iter().any(|id| id == "minecraft:painting_variant"),
                "{label}: 26.2 registry packets={ids:?}"
            );
            assert!(
                ids.iter().any(|id| id == "minecraft:jukebox_song"),
                "{label}: 26.2 registry packets={ids:?}"
            );
            assert!(
                !ids.iter().any(|id| id == "minecraft:sulfur_cube_archetype"),
                "{label}: sulfur_cube_archetype must not be synced"
            );
            let jukebox = list
                .iter()
                .find(|writer| {
                    let mut msg = ByteMessage::new();
                    writer(&mut msg, Version::V26_2);
                    let bytes = msg.to_byte_array();
                    bytes
                        .windows(b"minecraft:bounce".len())
                        .any(|w| w == b"minecraft:bounce")
                })
                .is_some();
            assert!(jukebox, "{label}: jukebox_song packet missing bounce");
        }
    }

    #[test]
    fn v26_3_uses_vanilla_registry_and_tag_sets() {
        let registry = DimensionRegistry::load();
        let version = Version::V26_3;
        for include_nbt in [true, false] {
            let writers = registry.create_registries_for_version(version, include_nbt);
            let ids = encoded_registry_ids(&writers, version);
            assert_eq!(ids.len(), 32);
            assert!(ids.iter().any(|id| id == "minecraft:sulfur_cube_archetype"));
            assert!(ids.iter().any(|id| id == "minecraft:block_transformer"));
        }
        let tags = read_update_tags(&registry, version);
        assert_eq!(tags.len(), 15);
        assert_eq!(tags.values().map(HashMap::len).sum::<usize>(), 773);
        assert_eq!(tags["minecraft:block"].len(), 300);
        assert_eq!(
            registry.biome_protocol_id(version, "minecraft:dappled_forest"),
            Some(8)
        );
        assert_eq!(
            registry.biome_protocol_id(version, "minecraft:plains"),
            Some(41)
        );
    }

    #[test]
    fn compact_registries_skip_optional_entries_and_keep_required_ones() {
        let registry = DimensionRegistry::load();
        for version in [Version::V1_21, Version::V26_3] {
            let full = encoded_registry_ids(
                &registry.create_registries_for_version(version, false),
                version,
            );
            let compact = encoded_registry_ids(
                &registry.create_compact_registries_for_version(version, false),
                version,
            );
            assert!(compact.len() < full.len(), "{version:?}");
            assert!(compact.iter().any(|id| id == "minecraft:dimension_type"));
            assert!(compact.iter().any(|id| id == "minecraft:worldgen/biome"));
            assert!(compact.iter().any(|id| id == "minecraft:damage_type"));
            assert!(!compact.iter().any(|id| id == "minecraft:enchantment"));
            assert!(!compact.iter().any(|id| id == "minecraft:trim_pattern"));
            assert!(!compact.iter().any(|id| id == "minecraft:banner_pattern"));
        }
    }
}
