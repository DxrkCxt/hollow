// SPDX-License-Identifier: GPL-3.0-only

//! Sponge schematic v2/v3 loader and a versioned block grid for chunk encoding.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use crab_nbt::{Nbt, NbtCompound, NbtTag};
use flate2::read::GzDecoder;
use hollow_protocol::registry::Version;

use crate::block_palette::{self, ResolvedBlock};

#[derive(Clone, Debug)]
pub struct SchematicBlockEntity {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: String,
    pub nbt: NbtCompound,
}

impl SchematicBlockEntity {
    pub fn data(&self) -> &NbtCompound {
        self.nbt.get_compound("Data").unwrap_or(&self.nbt)
    }
}

#[derive(Clone, Debug)]
pub struct SchematicWorld {
    pub width: i32,
    pub height: i32,
    pub length: i32,
    palette: Vec<String>,
    resolved_palettes: [OnceLock<Box<[ResolvedBlock]>>; Version::VALUES.len()],
    /// Palette indices, YZX order.
    blocks: Vec<i32>,
    pub block_entities: Vec<SchematicBlockEntity>,
}

#[derive(Debug)]
pub enum SchematicError {
    Io(std::io::Error),
    Nbt(String),
    Format(&'static str),
}

impl std::fmt::Display for SchematicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SchematicError::Io(e) => write!(f, "schematic io: {e}"),
            SchematicError::Nbt(e) => write!(f, "schematic nbt: {e}"),
            SchematicError::Format(e) => write!(f, "schematic: {e}"),
        }
    }
}

impl std::error::Error for SchematicError {}

impl From<std::io::Error> for SchematicError {
    fn from(e: std::io::Error) -> Self {
        SchematicError::Io(e)
    }
}

impl SchematicWorld {
    pub fn load(path: &Path) -> Result<Self, SchematicError> {
        let bytes = std::fs::read(path)?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SchematicError> {
        let nbt = decode_nbt(bytes)?;
        let root = find_schematic_root(&nbt);
        let version = int_of(root, "Version").unwrap_or(2);
        if !(2..=3).contains(&version) {
            return Err(SchematicError::Format("only Sponge schematic v2/v3"));
        }
        let width = i32::from(short_of(root, "Width").unwrap_or(0) as u16);
        let height = i32::from(short_of(root, "Height").unwrap_or(0) as u16);
        let length = i32::from(short_of(root, "Length").unwrap_or(0) as u16);
        if width <= 0 || height <= 0 || length <= 0 {
            return Err(SchematicError::Format("invalid dimensions"));
        }

        let blocks_tag = if version >= 3 {
            compound_of(root, "Blocks").unwrap_or(root)
        } else {
            root
        };
        let palette_nbt =
            compound_of(blocks_tag, "Palette").ok_or(SchematicError::Format("missing Palette"))?;
        let mut remap = HashMap::with_capacity(palette_nbt.child_tags.len());
        let mut palette = Vec::with_capacity(palette_nbt.child_tags.len());
        for (name, tag) in &palette_nbt.child_tags {
            let id = match tag {
                NbtTag::Int(v) => *v,
                NbtTag::Short(v) => i32::from(*v),
                NbtTag::Byte(v) => i32::from(*v),
                _ => continue,
            };
            if id >= 0 {
                remap.insert(id, palette.len() as i32);
                palette.push(name.clone());
            }
        }

        let data = byte_array_of(blocks_tag, "BlockData")
            .or_else(|| byte_array_of(blocks_tag, "Data"))
            .ok_or(SchematicError::Format("missing BlockData"))?;
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|count| count.checked_mul(length as usize))
            .ok_or(SchematicError::Format("schematic dimensions are too large"))?;
        if expected > data.len() {
            return Err(SchematicError::Format("truncated BlockData"));
        }
        let mut indices = decode_varints(&data, expected)?;
        for index in &mut indices {
            *index = remap.get(index).copied().unwrap_or(-1);
        }

        let be_list = list_of(blocks_tag, "BlockEntities")
            .or_else(|| list_of(blocks_tag, "TileEntities"))
            .unwrap_or(&[]);
        let mut block_entities = Vec::new();
        for tag in be_list {
            let NbtTag::Compound(c) = tag else { continue };
            let id = c
                .get_string("Id")
                .or_else(|| c.get_string("id"))
                .cloned()
                .unwrap_or_default();
            let (x, y, z) = pos_of(c);
            block_entities.push(SchematicBlockEntity {
                x,
                y,
                z,
                id,
                nbt: c.clone(),
            });
        }

        Ok(Self {
            width,
            height,
            length,
            palette,
            resolved_palettes: [const { OnceLock::new() }; Version::VALUES.len()],
            blocks: indices,
            block_entities,
        })
    }

    pub fn block_at(&self, x: i32, y: i32, z: i32) -> &str {
        if x < 0 || y < 0 || z < 0 || x >= self.width || y >= self.height || z >= self.length {
            return "minecraft:air";
        }
        let idx =
            (y as usize * self.length as usize + z as usize) * self.width as usize + x as usize;
        let pal = self.blocks.get(idx).copied().unwrap_or(0);
        self.palette
            .get(pal as usize)
            .map(String::as_str)
            .unwrap_or("minecraft:air")
    }

    pub fn resolved(&self, x: i32, y: i32, z: i32, version: Version) -> ResolvedBlock {
        self.with_palette(version).block_at(x, y, z)
    }

    /// Resolve block names and properties once per schematic palette and protocol.
    pub fn with_palette(&self, version: Version) -> ResolvedSchematic<'_> {
        let palette = self.resolved_palettes[version as usize].get_or_init(|| {
            self.palette
                .iter()
                .map(|block| block_palette::resolve(block, version))
                .collect()
        });
        ResolvedSchematic {
            world: self,
            palette,
            air: ResolvedBlock {
                state_id: block_palette::air_id(version),
                emit: 0,
                filter: 0,
                transparent: true,
                motion_blocking: false,
                has_fluid: false,
                is_air: true,
            },
        }
    }

    pub fn chunk_range(&self) -> (i32, i32, i32, i32) {
        let max_x = (self.width - 1) >> 4;
        let max_z = (self.length - 1) >> 4;
        (0, 0, max_x, max_z)
    }
}

#[derive(Clone, Copy)]
pub struct ResolvedSchematic<'a> {
    pub(crate) world: &'a SchematicWorld,
    palette: &'a [ResolvedBlock],
    pub air: ResolvedBlock,
}

impl ResolvedSchematic<'_> {
    pub(crate) fn has_light_sources(self) -> bool {
        self.palette.iter().any(|block| block.emit != 0)
    }

    pub fn block_at(self, x: i32, y: i32, z: i32) -> ResolvedBlock {
        if x < 0
            || y < 0
            || z < 0
            || x >= self.world.width
            || y >= self.world.height
            || z >= self.world.length
        {
            return self.air;
        }
        let index = (y as usize * self.world.length as usize + z as usize)
            * self.world.width as usize
            + x as usize;
        self.world
            .blocks
            .get(index)
            .and_then(|&index| self.palette.get(index as usize))
            .copied()
            .unwrap_or(self.air)
    }

    pub fn intersects_section(self, chunk_x: i32, chunk_z: i32, section_y: i32) -> bool {
        (0..=(self.world.width - 1).div_euclid(16)).contains(&chunk_x)
            && (0..=(self.world.length - 1).div_euclid(16)).contains(&chunk_z)
            && section_y > -16
            && section_y < self.world.height
    }

    pub fn line_top(self, x: i32, z: i32, min_y: i32, height: i32) -> Option<i32> {
        if !(0..self.world.width).contains(&x) || !(0..self.world.length).contains(&z) {
            return None;
        }
        (min_y.max(0)..min_y.saturating_add(height).min(self.world.height))
            .rev()
            .find(|&y| self.block_at(x, y, z).motion_blocking)
    }
}

fn decode_nbt(bytes: &[u8]) -> Result<Nbt, SchematicError> {
    const MAX_SCHEMATIC_BYTES: u64 = 64 * 1024 * 1024;
    let mut decoded = Vec::new();
    if bytes.first() == Some(&0x1f) && bytes.get(1) == Some(&0x8b) {
        GzDecoder::new(bytes)
            .take(MAX_SCHEMATIC_BYTES + 1)
            .read_to_end(&mut decoded)
            .map_err(|e| SchematicError::Nbt(e.to_string()))?;
        if decoded.len() as u64 > MAX_SCHEMATIC_BYTES {
            return Err(SchematicError::Format(
                "decompressed schematic exceeds 64 MiB limit",
            ));
        }
    } else {
        if bytes.len() as u64 > MAX_SCHEMATIC_BYTES {
            return Err(SchematicError::Format("schematic exceeds 64 MiB limit"));
        }
        decoded.extend_from_slice(bytes);
    }
    Nbt::read(&mut bytes::Bytes::from(decoded)).map_err(|e| SchematicError::Nbt(e.to_string()))
}

fn find_schematic_root(nbt: &Nbt) -> &NbtCompound {
    if nbt.name.eq_ignore_ascii_case("schematic") {
        return &nbt.root_tag;
    }
    if let Some(NbtTag::Compound(c)) = nbt
        .root_tag
        .child_tags
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("schematic"))
        .map(|(_, t)| t)
    {
        return c;
    }
    &nbt.root_tag
}

fn int_of(c: &NbtCompound, k: &str) -> Option<i32> {
    match c.get(k)? {
        NbtTag::Int(v) => Some(*v),
        NbtTag::Short(v) => Some(i32::from(*v)),
        NbtTag::Byte(v) => Some(i32::from(*v)),
        _ => None,
    }
}

fn short_of(c: &NbtCompound, k: &str) -> Option<i16> {
    match c.get(k)? {
        NbtTag::Short(v) => Some(*v),
        NbtTag::Int(v) => Some(*v as i16),
        _ => None,
    }
}

fn compound_of<'a>(c: &'a NbtCompound, k: &str) -> Option<&'a NbtCompound> {
    match c.get(k)? {
        NbtTag::Compound(inner) => Some(inner),
        _ => None,
    }
}

fn list_of<'a>(c: &'a NbtCompound, k: &str) -> Option<&'a [NbtTag]> {
    match c.get(k)? {
        NbtTag::List(l) => Some(l),
        _ => None,
    }
}

fn byte_array_of<'a>(c: &'a NbtCompound, k: &str) -> Option<Cow<'a, [u8]>> {
    match c.get(k)? {
        NbtTag::ByteArray(b) => Some(Cow::Borrowed(b)),
        NbtTag::IntArray(ints) => Some(Cow::Owned(ints.iter().map(|i| *i as u8).collect())),
        _ => None,
    }
}

fn pos_of(c: &NbtCompound) -> (i32, i32, i32) {
    if let Some(NbtTag::IntArray(a)) = c.get("Pos")
        && a.len() >= 3
    {
        return (a[0], a[1], a[2]);
    }
    (
        int_of(c, "x").or_else(|| int_of(c, "X")).unwrap_or(0),
        int_of(c, "y").or_else(|| int_of(c, "Y")).unwrap_or(0),
        int_of(c, "z").or_else(|| int_of(c, "Z")).unwrap_or(0),
    )
}

fn decode_varints(data: &[u8], expected: usize) -> Result<Vec<i32>, SchematicError> {
    let mut out = Vec::with_capacity(expected);
    let mut i = 0;
    while i < data.len() && out.len() < expected {
        let mut n = 0u32;
        let mut shift = 0;
        let mut terminated = false;
        while i < data.len() {
            let b = data[i];
            i += 1;
            n |= u32::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                terminated = true;
                break;
            }
            shift += 7;
            if shift > 28 {
                return Err(SchematicError::Format("varint overflow in BlockData"));
            }
        }
        if !terminated {
            return Err(SchematicError::Format("truncated varint in BlockData"));
        }
        out.push(n as i32);
    }
    if out.len() != expected {
        return Err(SchematicError::Format("truncated BlockData"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::decode_varints;

    #[test]
    fn varints_round() {
        let v = decode_varints(&[0, 1, 127, 0x80, 0x01], 4).unwrap();
        assert_eq!(v, vec![0, 1, 127, 128]);
        assert!(decode_varints(&[0x80, 0x01], 2).is_err());
    }
}
