// SPDX-License-Identifier: GPL-3.0-only

//! Schematic chunk data for the pre-1.18 chunk and light packets.

use crab_nbt::NbtTag;
use hollow_protocol::ByteMessage;
use hollow_protocol::packet::PacketOut;
use hollow_protocol::registry::{PacketKind, Version};
use hollow_world::SchematicWorld;
use hollow_world::schematic::ResolvedSchematic;
use hollow_world::schematic_light::ChunkLighting;

use super::chunk_with_light::{
    schematic_heights, section_blocks, write_heightmaps, write_id_palette,
};

const LEGACY_HEIGHT: i32 = 256;
const SECTIONS: usize = LEGACY_HEIGHT as usize / 16;
const LIGHT_SECTIONS: usize = SECTIONS + 2;
const ALL_LIGHT: u32 = (1 << LIGHT_SECTIONS) - 1;
const PLAINS: i32 = 1;

pub(crate) struct LegacyChunk<'a> {
    pub x: i32,
    pub z: i32,
    world: &'a SchematicWorld,
    palette: ResolvedSchematic<'a>,
    lighting: ChunkLighting,
    has_sky: bool,
}

impl<'a> LegacyChunk<'a> {
    pub(crate) fn new(
        world: &'a SchematicWorld,
        version: Version,
        x: i32,
        z: i32,
        has_sky: bool,
    ) -> Self {
        let palette = world.with_palette(version);
        Self {
            x,
            z,
            world,
            palette,
            lighting: ChunkLighting::calculate(palette, x, z, 0, SECTIONS, has_sky),
            has_sky,
        }
    }

    fn write_block_entities(&self, output: &mut ByteMessage, version: Version) {
        let entities = || {
            self.world.block_entities.iter().filter(|entity| {
                entity.x.div_euclid(16) == self.x
                    && entity.z.div_euclid(16) == self.z
                    && (0..LEGACY_HEIGHT).contains(&entity.y)
            })
        };
        output.write_var_int(entities().count() as i32);
        for entity in entities() {
            let mut fields = entity.data().clone();
            fields.child_tags.retain(|(name, _)| {
                !matches!(name.as_str(), "Id" | "id" | "Pos" | "x" | "y" | "z")
            });
            fields.child_tags.extend([
                ("id".into(), NbtTag::String(entity.id.clone())),
                ("x".into(), NbtTag::Int(entity.x)),
                ("y".into(), NbtTag::Int(entity.y)),
                ("z".into(), NbtTag::Int(entity.z)),
            ]);
            output.write_compound_tag(&fields, version);
        }
    }
}

impl PacketOut for LegacyChunk<'_> {
    fn encode(&self, output: &mut ByteMessage, version: Version) {
        let inline_light = version.less(Version::V1_14);
        let mut body = ByteMessage::new();
        let mut section_mask = 0u32;
        for section in 0..SECTIONS {
            let (ids, non_air, _) =
                section_blocks(self.palette, self.x, self.z, section as i32 * 16);
            let light_index = section + 1;
            let requires_inline_light = inline_light
                && (self.lighting.nonzero(light_index, false)
                    || (self.has_sky
                        && self
                            .lighting
                            .bytes(light_index, true)
                            .iter()
                            .any(|&byte| byte != 0xff)));
            if non_air == 0 && !requires_inline_light {
                continue;
            }
            section_mask |= 1 << section;
            if !inline_light {
                body.write_i16(non_air);
            }
            write_id_palette(&mut body, version, &ids);
            if inline_light {
                body.write_bytes(self.lighting.bytes(light_index, false));
                if self.has_sky {
                    body.write_bytes(self.lighting.bytes(light_index, true));
                }
            }
        }
        if version.less(Version::V1_15) {
            for _ in 0..256 {
                body.write_i32(PLAINS);
            }
        }

        output.write_i32(self.x);
        output.write_i32(self.z);
        if version.less(Version::V1_17) {
            output.write_bool(true);
            if version.from_to(Version::V1_16, Version::V1_16_1) {
                output.write_bool(false);
            }
            output.write_var_int(section_mask as i32);
        } else {
            write_bitset(output, section_mask);
        }
        if !inline_light {
            let heights = schematic_heights(self.palette, self.x, self.z, 0, LEGACY_HEIGHT);
            write_heightmaps(output, version, LEGACY_HEIGHT, &heights);
        }
        if version.more_or_equal(Version::V1_16_2) {
            output.write_var_int(1024);
            for _ in 0..1024 {
                output.write_var_int(PLAINS);
            }
        } else if version.more_or_equal(Version::V1_15) {
            for _ in 0..1024 {
                output.write_i32(PLAINS);
            }
        }
        output.write_var_int(body.as_read_slice().len() as i32);
        output.write_bytes(body.as_read_slice());
        self.write_block_entities(output, version);
    }

    fn kind(&self) -> PacketKind {
        PacketKind::ChunkData
    }
}

pub(crate) struct LegacyChunkLight<'a, 'world>(pub &'a LegacyChunk<'world>);

impl PacketOut for LegacyChunkLight<'_, '_> {
    fn encode(&self, output: &mut ByteMessage, version: Version) {
        output.write_var_int(self.0.x);
        output.write_var_int(self.0.z);
        if version.more_or_equal(Version::V1_16) {
            output.write_bool(true);
        }
        let lighting = &self.0.lighting;
        let mask = |sky| {
            (0..LIGHT_SECTIONS)
                .filter(|&index| lighting.nonzero(index, sky))
                .fold(0u32, |bits, index| bits | (1 << index))
        };
        let sky = mask(true);
        let block = mask(false);
        let count_prefixed = version.more_or_equal(Version::V1_17);
        for bits in [sky, block, ALL_LIGHT ^ sky, ALL_LIGHT ^ block] {
            if count_prefixed {
                write_bitset(output, bits);
            } else {
                output.write_var_int(bits as i32);
            }
        }
        for (present, sky) in [(sky, true), (block, false)] {
            if count_prefixed {
                output.write_var_int(present.count_ones() as i32);
            }
            for index in (0..LIGHT_SECTIONS).filter(|&index| present & (1 << index) != 0) {
                let array = lighting.bytes(index, sky);
                output.write_var_int(array.len() as i32);
                output.write_bytes(array);
            }
        }
    }

    fn kind(&self) -> PacketKind {
        PacketKind::UpdateLight
    }
}

fn write_bitset(output: &mut ByteMessage, bits: u32) {
    output.write_var_int(i32::from(bits != 0));
    if bits != 0 {
        output.write_i64(i64::from(bits));
    }
}
