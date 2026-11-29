// SPDX-License-Identifier: GPL-3.0-only

use std::sync::OnceLock;

use crab_nbt::{NbtCompound, NbtTag};
use hollow_data::NamespacedKey;

use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};
use hollow_world::schematic::ResolvedSchematic;
use hollow_world::schematic_light::ChunkLighting;
use hollow_world::{DimensionRegistry, VersionedDimension};

// HeightMapType ordinal values match Java's enum declaration order.
const HEIGHTMAP_MOTION_BLOCKING_ORDINAL: i32 = 4;
static PLAINS_BIOME_IDS: [OnceLock<i32>; Version::VALUES.len()] =
    [const { OnceLock::new() }; Version::VALUES.len()];

fn resolve_plains_biome(version: Version, registry: &DimensionRegistry) -> i32 {
    registry
        .biome_protocol_id(version, "minecraft:plains")
        .unwrap_or(1)
}

pub(crate) fn prepare_plains_biome(version: Version, registry: &DimensionRegistry) {
    PLAINS_BIOME_IDS[version as usize].get_or_init(|| resolve_plains_biome(version, registry));
}

fn plains_biome_id(version: Version) -> i32 {
    *PLAINS_BIOME_IDS[version as usize]
        .get_or_init(|| resolve_plains_biome(version, &DimensionRegistry::load()))
}

#[derive(Clone, Debug)]
pub struct PacketChunkWithLight {
    pub x: i32,
    pub z: i32,
    sections: [i32; Version::VALUES.len()],
    min_y: [i32; Version::VALUES.len()],
    has_sky_light: bool,
    is_end: bool,
    schematic_has_sky: [bool; Version::VALUES.len()],
    pub schematic: Option<std::sync::Arc<hollow_world::SchematicWorld>>,
}

impl PacketChunkWithLight {
    pub fn new(x: i32, z: i32, dimension: VersionedDimension) -> Self {
        Self::from_dimension(x, z, &dimension)
    }

    pub(crate) fn from_dimension(x: i32, z: i32, dimension: &VersionedDimension) -> Self {
        let sections = std::array::from_fn(|index| {
            dimension
                .per_version_dimensions
                .get(&Version::VALUES[index])
                .map_or(0, |dim| dim.height / 16)
        });
        let min_y = std::array::from_fn(|index| {
            dimension
                .per_version_dimensions
                .get(&Version::VALUES[index])
                .and_then(|dim| dim.default_codec.get_int("min_y"))
                .unwrap_or(0)
        });
        let has_sky_light = dimension.legacy_dimension_id() == 0;
        let key = dimension.key();
        let is_end = key.namespace == NamespacedKey::MINECRAFT_NAMESPACE && key.key == "the_end";
        let schematic_has_sky = std::array::from_fn(|index| {
            dimension
                .per_version_dimensions
                .get(&Version::VALUES[index])
                .and_then(|dim| match dim.default_codec.get("has_skylight") {
                    Some(NbtTag::Byte(value)) => Some(*value),
                    _ => None,
                })
                .map_or(has_sky_light, |value| value != 0)
        });
        PacketChunkWithLight {
            x,
            z,
            sections,
            min_y,
            has_sky_light,
            is_end,
            schematic_has_sky,
            schematic: None,
        }
    }

    pub fn with_schematic(
        x: i32,
        z: i32,
        dimension: VersionedDimension,
        schematic: std::sync::Arc<hollow_world::SchematicWorld>,
    ) -> Self {
        let mut packet = Self::new(x, z, dimension);
        packet.schematic = Some(schematic);
        packet
    }
}

impl PacketOut for PacketChunkWithLight {
    fn encode(&self, buf: &mut ByteMessage, version: Version) {
        buf.write_i32(self.x);
        buf.write_i32(self.z);

        if let Some(world) = &self.schematic {
            let palette = world.with_palette(version);
            let index = version as usize;
            let min_y = self.min_y[index];
            let height = self.sections[index] * 16;
            let heights = schematic_heights(palette, self.x, self.z, min_y, height);
            write_heightmaps(buf, version, height, &heights);
            self.write_schematic_blocks(buf, version, palette);
            self.write_schematic_block_entities(buf, version, world);
            if version.from_to(Version::V1_18, Version::V1_19_4) {
                buf.write_bool(true);
            }
            self.write_schematic_light(buf, version, palette);
        } else {
            write_heightmaps(
                buf,
                version,
                self.sections[version as usize] * 16,
                &[0; 256],
            );
            self.write_blocks_data(buf, version);
            buf.write_var_int(0);
            if version.from_to(Version::V1_18, Version::V1_19_4) {
                buf.write_bool(true);
            }
            self.write_light_data(buf, version);
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::ChunkWithLight
    }
}

impl PacketChunkWithLight {
    fn write_blocks_data(&self, buf: &mut ByteMessage, version: Version) {
        let sections = self.sections[version as usize];
        let section_bytes = create_empty_section_bytes(version);
        let section_len = section_bytes.len() as i32;
        buf.write_var_int(section_len * sections);
        for _ in 0..sections {
            buf.write_bytes(&section_bytes);
        }
    }

    fn write_schematic_blocks(
        &self,
        buf: &mut ByteMessage,
        version: Version,
        world: ResolvedSchematic<'_>,
    ) {
        let sections = self.sections[version as usize] as usize;
        let min_y = self.min_y[version as usize];
        let mut body = ByteMessage::new();
        for si in 0..sections {
            let y0 = min_y + (si as i32) * 16;
            write_filled_section(&mut body, version, world, self.x, self.z, y0);
        }
        let bytes = body.as_read_slice();
        buf.write_var_int(bytes.len() as i32);
        buf.write_bytes(bytes);
    }

    fn write_schematic_block_entities(
        &self,
        buf: &mut ByteMessage,
        version: Version,
        world: &hollow_world::SchematicWorld,
    ) {
        let index = version as usize;
        let min_y = self.min_y[index];
        let max_y = min_y + self.sections[index] * 16;
        let min_x = i64::from(self.x) * 16;
        let min_z = i64::from(self.z) * 16;
        let ents: Vec<_> = world
            .block_entities
            .iter()
            .filter_map(|e| {
                let (x, z) = (i64::from(e.x), i64::from(e.z));
                if !(min_x..min_x + 16).contains(&x)
                    || !(min_z..min_z + 16).contains(&z)
                    || !(min_y..max_y).contains(&e.y)
                {
                    return None;
                }
                let id = if version.more_or_equal(Version::V26_3) {
                    hollow_world::block_palette::block_entity_id(&e.id, version)?
                } else {
                    block_entity_type(&e.id, version)?
                };
                Some((e, id))
            })
            .collect();
        buf.write_var_int(ents.len() as i32);
        for (e, id) in ents {
            let lx = (e.x & 15) as u8;
            let lz = (e.z & 15) as u8;
            buf.write_u8((lx << 4) | lz);
            buf.write_i16(e.y as i16);
            buf.write_var_int(id);
            let mut clean = e.data().clone();
            clean.child_tags.retain(|(k, _)| k != "Pos" && k != "Id");
            buf.write_compound_tag(&clean, version);
        }
    }

    fn write_schematic_light(
        &self,
        buf: &mut ByteMessage,
        version: Version,
        world: ResolvedSchematic<'_>,
    ) {
        let index = version as usize;
        let sections = self.sections[index] as usize;
        let light = ChunkLighting::calculate(
            world,
            self.x,
            self.z,
            self.min_y[index],
            sections,
            self.schematic_has_sky[index],
        );
        let full = (1u64 << (sections + 2)) - 1;
        let mask = |sky| {
            if version.more_or_equal(Version::V26_2) {
                full
            } else {
                (0..sections + 2)
                    .filter(|&section| light.nonzero(section, sky))
                    .fold(0, |bits, section| bits | (1 << section))
            }
        };
        let sky = mask(true);
        let block = mask(false);
        for bits in [sky, block, full ^ sky, full ^ block] {
            write_light_mask_bits(buf, version, bits);
        }
        for (bits, sky) in [(sky, true), (block, false)] {
            buf.write_var_int(bits.count_ones() as i32);
            for section in (0..sections + 2).filter(|&section| bits & (1 << section) != 0) {
                let bytes = light.bytes(section, sky);
                buf.write_var_int(bytes.len() as i32);
                buf.write_bytes(bytes);
            }
        }
    }

    fn write_light_data(&self, buf: &mut ByteMessage, version: Version) {
        // Keep the 26.2 join workaround. The stock 26.3 client joins an
        // empty End with both layers marked empty, including the boundary slices.
        let bits = self.sections[version as usize] as usize + 2;
        let explicit =
            version.more_or_equal(Version::V26_2) && !(version == Version::V26_3 && self.is_end);
        let send_sky = explicit || self.has_sky_light;
        let send_block = explicit;
        // The empty masks explicitly queue all-zero sections without a data array.
        write_light_mask(buf, version, if send_sky { bits } else { 0 });
        write_light_mask(buf, version, if send_block { bits } else { 0 });
        write_light_mask(buf, version, if send_sky { 0 } else { bits });
        write_light_mask(buf, version, if send_block { 0 } else { bits });

        let full = [0xFFu8; 2048];
        let empty = [0u8; 2048];
        let sky_arrays = if send_sky { bits } else { 0 };
        buf.write_var_int(sky_arrays as i32);
        for _ in 0..sky_arrays {
            buf.write_var_int(2048);
            buf.write_bytes(&full);
        }
        let block_arrays = if send_block { bits } else { 0 };
        buf.write_var_int(block_arrays as i32);
        for _ in 0..block_arrays {
            buf.write_var_int(2048);
            buf.write_bytes(&empty);
        }
    }
}

/// Sets every section bit. 26.3 uses BitSet.toByteArray() with the least significant byte first.
fn write_light_mask(buf: &mut ByteMessage, version: Version, num_bits: usize) {
    write_light_mask_bits(buf, version, (1u64 << num_bits) - 1);
}

fn write_light_mask_bits(buf: &mut ByteMessage, version: Version, bits: u64) {
    if version.more_or_equal(Version::V26_3) {
        let byte_count = (u64::BITS - bits.leading_zeros()).div_ceil(8) as usize;
        buf.write_var_int(byte_count as i32);
        buf.write_bytes(&bits.to_le_bytes()[..byte_count]);
    } else if bits == 0 {
        buf.write_var_int(0);
    } else {
        buf.write_var_int(1);
        buf.write_i64(bits as i64);
    }
}

/// Build the bytes for one empty chunk section, mirroring Java's createEmptySection.
fn create_empty_section_bytes(version: Version) -> Vec<u8> {
    let mut sec = ByteMessage::new();

    sec.write_i16(0); // non-air block count

    if version.more_or_equal(Version::V26_1) {
        sec.write_i16(0); // fluid count (new in 26.1)
    }

    // blocks palette (single-valued air)
    write_palette(&mut sec, version, 0, 0);
    // biomes palette (single-valued plains)
    write_palette(&mut sec, version, 0, plains_biome_id(version));

    sec.to_byte_array()
}

/// Port of writePalette(buf, version, paletteFactory, storage=[]).
/// `palette_id` is the byte written as the palette type (0 = single value),
/// `palette_data` is the VarInt written as the palette's data value.
fn write_palette(buf: &mut ByteMessage, version: Version, palette_id: u8, palette_data: i32) {
    buf.write_u8(palette_id);
    buf.write_var_int(palette_data);

    // Storage array is always empty (long[0])
    if version.more_or_equal(Version::V1_21_5) {
        // No length prefix in 1.21.5+
        // (no longs to write)
    } else {
        buf.write_var_int(0); // storage.length = 0
        // (no longs to write)
    }
}

pub(super) fn write_heightmaps(
    buf: &mut ByteMessage,
    version: Version,
    world_height: i32,
    heights: &[u64; 256],
) {
    let bits = (u32::BITS - (world_height as u32).leading_zeros()).max(1) as u8;
    let packed = pack_bits(heights.iter().copied(), heights.len(), bits, version);
    if version.more_or_equal(Version::V1_21_5) {
        buf.write_var_int(1);
        buf.write_var_int(HEIGHTMAP_MOTION_BLOCKING_ORDINAL);
        buf.write_var_int(packed.len() as i32);
        for long in packed {
            buf.write_i64(long as i64);
        }
    } else {
        let mut root = NbtCompound::new();
        root.child_tags.push((
            "MOTION_BLOCKING".to_string(),
            NbtTag::LongArray(packed.into_iter().map(|long| long as i64).collect()),
        ));
        buf.write_compound_tag(&root, version);
    }
}

pub(super) fn schematic_heights(
    world: ResolvedSchematic<'_>,
    chunk_x: i32,
    chunk_z: i32,
    min_y: i32,
    height: i32,
) -> [u64; 256] {
    let base_x = chunk_x.saturating_mul(16);
    let base_z = chunk_z.saturating_mul(16);
    let mut heights = [0; 256];
    for z in 0..16 {
        for x in 0..16 {
            let (world_x, world_z) = (base_x.saturating_add(x), base_z.saturating_add(z));
            if let Some(top) = world.line_top(world_x, world_z, min_y, height) {
                heights[(16 * z + x) as usize] = (top + 1 - min_y) as u64;
            }
        }
    }
    heights
}

pub(super) fn section_blocks(
    world: ResolvedSchematic<'_>,
    chunk_x: i32,
    chunk_z: i32,
    y0: i32,
) -> ([i32; 4096], i16, i16) {
    let mut non_air = 0i16;
    let mut fluid = 0i16;
    let air = world.air.state_id;
    let mut ids = [air; 4096];
    if !world.intersects_section(chunk_x, chunk_z, y0) {
        return (ids, non_air, fluid);
    }
    let base_x = chunk_x.saturating_mul(16);
    let base_z = chunk_z.saturating_mul(16);
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                let r = world.block_at(base_x.saturating_add(x), y0 + y, base_z.saturating_add(z));
                let idx = ((y * 16 + z) * 16 + x) as usize;
                ids[idx] = r.state_id;
                non_air += i16::from(!r.is_air);
                fluid += i16::from(r.has_fluid);
            }
        }
    }
    (ids, non_air, fluid)
}

fn write_filled_section(
    buf: &mut ByteMessage,
    version: Version,
    world: ResolvedSchematic<'_>,
    chunk_x: i32,
    chunk_z: i32,
    y0: i32,
) {
    let (ids, non_air, fluid) = section_blocks(world, chunk_x, chunk_z, y0);
    buf.write_i16(non_air);
    if version.more_or_equal(Version::V26_1) {
        buf.write_i16(fluid);
    }
    write_id_palette(buf, version, &ids);
    write_palette(buf, version, 0, plains_biome_id(version));
}

pub(super) fn write_id_palette(buf: &mut ByteMessage, version: Version, ids: &[i32]) {
    if ids.iter().all(|&id| id == ids[0]) {
        if version.more_or_equal(Version::V1_18) {
            write_palette(buf, version, 0, ids[0]);
        } else {
            buf.write_u8(4);
            buf.write_var_int(1);
            buf.write_var_int(ids[0]);
            buf.write_var_int(256);
            buf.write_bytes(&[0; 2048]);
        }
        return;
    }
    let mut uniq = Vec::new();
    let mut index_of = std::collections::HashMap::new();
    for &id in ids {
        if let std::collections::hash_map::Entry::Vacant(e) = index_of.entry(id) {
            e.insert(uniq.len());
            uniq.push(id);
            if uniq.len() > 256 {
                break;
            }
        }
    }
    let longs = if uniq.len() > 256 {
        let bits = hollow_world::block_palette::global_state_bits(version);
        buf.write_u8(bits);
        pack_bits(ids.iter().map(|&id| id as u64), ids.len(), bits, version)
    } else {
        let bits = (usize::BITS - (uniq.len() - 1).leading_zeros()).max(4) as u8;
        buf.write_u8(bits);
        buf.write_var_int(uniq.len() as i32);
        for id in &uniq {
            buf.write_var_int(*id);
        }
        pack_bits(
            ids.iter().map(|id| index_of[id] as u64),
            ids.len(),
            bits,
            version,
        )
    };
    if version.less(Version::V1_21_5) {
        buf.write_var_int(longs.len() as i32);
    }
    for l in longs {
        buf.write_i64(l as i64);
    }
}

fn pack_bits(
    values: impl Iterator<Item = u64>,
    len: usize,
    bits: u8,
    version: Version,
) -> Vec<u64> {
    let bits = bits as usize;
    if version.less(Version::V1_16) {
        let mut out = vec![0u64; (len * bits).div_ceil(64)];
        for (i, value) in values.enumerate() {
            let position = i * bits;
            let word = position / 64;
            let offset = position % 64;
            out[word] |= value << offset;
            if offset + bits > 64 {
                out[word + 1] |= value >> (64 - offset);
            }
        }
        return out;
    }
    let per_long = 64 / bits;
    let mut out = vec![0u64; len.div_ceil(per_long)];
    for (i, value) in values.enumerate() {
        let word = i / per_long;
        let offset = (i % per_long) * bits;
        out[word] |= value << offset;
    }
    out
}

fn block_entity_type(id: &str, version: Version) -> Option<i32> {
    let name = id.trim_start_matches("minecraft:").to_ascii_lowercase();
    match name.as_str() {
        "furnace" => Some(0),
        "chest" => Some(1),
        "trapped_chest" => Some(2),
        "ender_chest" => Some(3),
        "jukebox" => Some(4),
        "dispenser" => Some(5),
        "dropper" => Some(6),
        "sign" => Some(7),
        "hanging_sign" if version.more_or_equal(Version::V1_19_3) => Some(8),
        "skull" => Some(if version.more_or_equal(Version::V1_21_2) {
            16
        } else if version.more_or_equal(Version::V1_19_3) {
            15
        } else {
            14
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hollow_world::{DimensionRegistry, DimensionType};

    fn end_chunk() -> PacketChunkWithLight {
        let registry = DimensionRegistry::load();
        let dim = DimensionType::TheEnd.create_versioned_dimension(&registry);
        PacketChunkWithLight::new(0, 0, dim)
    }

    fn skip_bitset(buf: &mut ByteMessage) -> i32 {
        let longs = buf.read_var_int().expect("bitset long count");
        for _ in 0..longs {
            buf.read_i64().expect("bitset long");
        }
        longs
    }

    fn read_light_arrays(buf: &mut ByteMessage, expect: u8) -> i32 {
        let count = buf.read_var_int().expect("light array count");
        for _ in 0..count {
            let len = buf.read_var_int().expect("light array len");
            assert_eq!(len, 2048);
            let data = buf.read_bytes(2048).expect("light array");
            assert!(data.iter().all(|&b| b == expect), "light byte {expect:#x}");
        }
        count
    }

    #[test]
    fn v26_2_void_chunk_sends_full_sky_and_block_light() {
        let packet = end_chunk();
        let sections = packet.sections[Version::V26_2 as usize];
        assert_eq!(sections, 16, "THE_END is 256 tall in 26.2");
        let light_sections = sections + 2;

        let mut buf = ByteMessage::new();
        packet.encode(&mut buf, Version::V26_2);
        assert!(
            buf.readable_bytes() > 10_000,
            "void chunk without light arrays is ~450 bytes; got {}",
            buf.readable_bytes()
        );

        assert_eq!(buf.read_i32().unwrap(), 0);
        assert_eq!(buf.read_i32().unwrap(), 0);

        let maps = buf.read_var_int().unwrap();
        assert_eq!(maps, 1);
        assert_eq!(
            buf.read_var_int().unwrap(),
            HEIGHTMAP_MOTION_BLOCKING_ORDINAL
        );
        let longs = buf.read_var_int().unwrap();
        for _ in 0..longs {
            assert_eq!(buf.read_i64().unwrap(), 0);
        }

        let data_len = buf.read_var_int().unwrap() as usize;
        let data = buf.read_bytes(data_len).unwrap();
        assert_eq!(data.len() % sections as usize, 0);
        let per = data.len() / sections as usize;
        assert_eq!(
            &data[..8],
            &[0, 0, 0, 0, 0, 0, 0, 40],
            "air + 26.2 plains id 40, no storage"
        );
        assert_eq!(per, 8);

        assert_eq!(buf.read_var_int().unwrap(), 0, "no block entities");

        assert_eq!(skip_bitset(&mut buf), 1, "sky mask one long");
        assert_eq!(skip_bitset(&mut buf), 1, "block mask one long");
        assert_eq!(skip_bitset(&mut buf), 0, "empty sky mask");
        assert_eq!(skip_bitset(&mut buf), 0, "empty block mask");
        assert_eq!(read_light_arrays(&mut buf, 0xFF), light_sections);
        assert_eq!(read_light_arrays(&mut buf, 0x00), light_sections);
        assert_eq!(buf.readable_bytes(), 0, "no leftover chunk bytes");
    }

    #[test]
    fn v26_1_empty_section_includes_fluid_count() {
        let bytes = create_empty_section_bytes(Version::V26_1);
        let plains = plains_biome_id(Version::V26_1) as u8;
        assert_eq!(bytes, vec![0, 0, 0, 0, 0, 0, 0, plains]);
    }

    #[test]
    fn v1_21_void_in_the_end_marks_both_light_layers_empty() {
        let chunk = end_chunk();
        let mut light = ByteMessage::new();
        chunk.write_light_data(&mut light, Version::V1_21);

        assert_eq!(light.read_var_int().unwrap(), 0);
        assert_eq!(light.read_var_int().unwrap(), 0);
        for _ in 0..2 {
            assert_eq!(light.read_var_int().unwrap(), 1);
            let sections = chunk.sections[Version::V1_21 as usize] + 2;
            assert_eq!(light.read_i64().unwrap(), (1i64 << sections) - 1);
        }
        assert_eq!(light.read_var_int().unwrap(), 0);
        assert_eq!(light.read_var_int().unwrap(), 0);
        assert_eq!(light.readable_bytes(), 0);
    }

    #[test]
    fn v26_3_void_in_the_end_marks_both_light_layers_empty() {
        let chunk = end_chunk();
        let mut body = ByteMessage::new();
        chunk.encode(&mut body, Version::V26_3);

        assert!(body.readable_bytes() < 1024);
        assert!(
            body.as_read_slice()
                .ends_with(&[0, 0, 3, 0xff, 0xff, 0x03, 3, 0xff, 0xff, 0x03, 0, 0])
        );
    }

    #[test]
    fn v26_3_light_mask_uses_minimal_little_endian_bytes() {
        let mut message = ByteMessage::new();
        write_light_mask(&mut message, Version::V26_3, 18);
        write_light_mask(&mut message, Version::V26_3, 0);
        assert_eq!(message.as_read_slice(), &[3, 0xff, 0xff, 0x03, 0]);
    }

    #[test]
    fn v1_21_4_empty_section_prefixes_empty_storage() {
        let bytes = create_empty_section_bytes(Version::V1_21_4);
        let plains = plains_biome_id(Version::V1_21_4) as u8;
        assert_eq!(bytes, vec![0, 0, 0, 0, 0, 0, plains, 0]);
    }

    #[test]
    fn v26_2_empty_section_uses_plains_network_id() {
        let bytes = create_empty_section_bytes(Version::V26_2);
        assert_eq!(bytes, vec![0, 0, 0, 0, 0, 0, 0, 40]);
    }
}
