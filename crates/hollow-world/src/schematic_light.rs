// SPDX-License-Identifier: GPL-3.0-only

//! Static light propagation for a schematic surrounded by empty space.

use crate::schematic::ResolvedSchematic;

const RADIUS: i32 = 14;
const WIDTH: usize = 16 + 2 * RADIUS as usize;
const PLANE: usize = WIDTH * WIDTH;
const LIGHT_BYTES: usize = 2048;
static DARK: [u8; LIGHT_BYTES] = [0; LIGHT_BYTES];
static BRIGHT: [u8; LIGHT_BYTES] = [0xff; LIGHT_BYTES];

#[derive(Clone, Debug)]
enum Section {
    Dark,
    Bright,
    Mixed(Box<[u8; LIGHT_BYTES]>),
}

impl Section {
    fn bytes(&self) -> &[u8; LIGHT_BYTES] {
        match self {
            Self::Dark => &DARK,
            Self::Bright => &BRIGHT,
            Self::Mixed(data) => data,
        }
    }
}

/// Block and sky nibble arrays for one chunk, including the two padding sections.
pub struct ChunkLighting {
    block: Vec<Section>,
    sky: Vec<Section>,
    has_sky: bool,
}

impl ChunkLighting {
    pub fn calculate(
        world: ResolvedSchematic<'_>,
        chunk_x: i32,
        chunk_z: i32,
        min_y: i32,
        section_count: usize,
        has_sky: bool,
    ) -> Self {
        let mut lighting = Self {
            block: Vec::new(),
            sky: Vec::new(),
            has_sky,
        };
        let has_emitters = world.has_light_sources();
        if !has_sky && !has_emitters {
            return lighting;
        }
        let chunk_x = i64::from(chunk_x) * 16;
        let chunk_z = i64::from(chunk_z) * 16;
        if chunk_x + 15 + i64::from(RADIUS) < 0
            || chunk_z + 15 + i64::from(RADIUS) < 0
            || chunk_x - i64::from(RADIUS) >= i64::from(world.world.width)
            || chunk_z - i64::from(RADIUS) >= i64::from(world.world.length)
        {
            return lighting;
        }
        let origin_x = chunk_x as i32 - RADIUS;
        let origin_z = chunk_z as i32 - RADIUS;
        let world_top = min_y + section_count as i32 * 16;
        let block_top = world_top.min(world.world.height);
        if section_count == 0 || block_top <= min_y.max(0) {
            return lighting;
        }
        let section_base = min_y - 16;
        let bottom = if has_sky {
            section_base
        } else {
            section_base.max(min_y.max(0) - RADIUS)
        };
        let top = (world_top + 16).min(block_top + RADIUS);
        let cells = (top - bottom) as usize * PLANE;
        let mut filters = vec![0; cells];
        let mut block = has_emitters.then(|| vec![0; cells]);
        let mut has_emitter = false;
        for y in min_y.max(0)..block_top {
            for z in origin_z.max(0)..(origin_z + WIDTH as i32).min(world.world.length) {
                for x in origin_x.max(0)..(origin_x + WIDTH as i32).min(world.world.width) {
                    let state = world.block_at(x, y, z);
                    let index = ((y - bottom) as usize * WIDTH + (z - origin_z) as usize) * WIDTH
                        + (x - origin_x) as usize;
                    filters[index] = state.filter.min(15);
                    if let Some(block) = &mut block {
                        block[index] = state.emit.min(15);
                    }
                    has_emitter |= state.emit != 0;
                }
            }
        }
        if let Some(mut block) = block.filter(|_| has_emitter) {
            propagate(&filters, &mut block);
            lighting.block = pack_sections(&block, section_base - bottom, section_count + 2, 0);
        }
        if has_sky && filters.iter().any(|&filter| filter != 0) {
            let mut sky = vec![0; cells];
            for column in 0..PLANE {
                let mut level = 15u8;
                for i in (column..cells).step_by(PLANE).rev() {
                    let filter = filters[i];
                    if level != 15 || filter != 0 {
                        level = level.saturating_sub(filter.max(1));
                    }
                    sky[i] = level;
                }
            }
            propagate(&filters, &mut sky);
            lighting.sky = pack_sections(&sky, section_base - bottom, section_count + 2, 15);
        }
        lighting
    }

    /// Presence of a nonzero array for the protocol's empty-section mask.
    pub fn nonzero(&self, section: usize, sky: bool) -> bool {
        match self.section(section, sky) {
            Some(value) => !matches!(value, Section::Dark),
            None => sky && self.has_sky,
        }
    }

    pub fn bytes(&self, section: usize, sky: bool) -> &[u8; LIGHT_BYTES] {
        self.section(section, sky).map_or(
            if sky && self.has_sky { &BRIGHT } else { &DARK },
            Section::bytes,
        )
    }

    fn section(&self, section: usize, sky: bool) -> Option<&Section> {
        if sky {
            self.sky.get(section)
        } else {
            self.block.get(section)
        }
    }
}

fn pack_sections(levels: &[u8], start: i32, count: usize, default: u8) -> Vec<Section> {
    (0..count)
        .map(|section| {
            let base = start + section as i32 * 16;
            let mut bytes = [0; LIGHT_BYTES];
            for y in 0..16 {
                let plane = (base + y) as usize;
                for z in 0..16 {
                    let output = &mut bytes[((y as usize * 16 + z) * 8)..][..8];
                    if base + y < 0 || plane >= levels.len() / PLANE {
                        output.fill(default | default << 4);
                    } else {
                        let source =
                            (plane * WIDTH + z + RADIUS as usize) * WIDTH + RADIUS as usize;
                        for (byte, levels) in output
                            .iter_mut()
                            .zip(levels[source..][..16].as_chunks::<2>().0)
                        {
                            *byte = levels[0] | levels[1] << 4;
                        }
                    }
                }
            }
            if bytes.iter().all(|&b| b == 0) {
                Section::Dark
            } else if bytes.iter().all(|&b| b == 0xff) {
                Section::Bright
            } else {
                Section::Mixed(Box::new(bytes))
            }
        })
        .collect()
}

fn neighbours(index: usize, cells: usize) -> impl Iterator<Item = usize> {
    let x = index % WIDTH;
    let z = index / WIDTH % WIDTH;
    [
        (x > 0).then(|| index - 1),
        (x + 1 < WIDTH).then(|| index + 1),
        (z > 0).then(|| index - WIDTH),
        (z + 1 < WIDTH).then(|| index + WIDTH),
        (index >= PLANE).then(|| index - PLANE),
        (index + PLANE < cells).then(|| index + PLANE),
    ]
    .into_iter()
    .flatten()
}

fn propagate(filters: &[u8], levels: &mut [u8]) {
    // Visit only the boundaries of direct light. This avoids queueing entire
    // fully lit air columns when most of the schematic is open to the sky.
    let mut pending: [Vec<usize>; 16] = std::array::from_fn(|_| Vec::new());
    for index in 0..levels.len() {
        if filters[index] >= 15 || levels[index] >= 14 {
            continue;
        }
        let brightest = neighbours(index, levels.len())
            .map(|neighbour| levels[neighbour])
            .max()
            .unwrap_or(0);
        let level = brightest.saturating_sub(filters[index].max(1));
        if level > levels[index] {
            levels[index] = level;
            if level > 1 {
                pending[level as usize].push(index);
            }
        }
    }
    for level in (2..15u8).rev() {
        while let Some(index) = pending[level as usize].pop() {
            if levels[index] != level {
                continue;
            }
            for neighbour in neighbours(index, levels.len()) {
                let incoming = level.saturating_sub(filters[neighbour].max(1));
                if incoming > levels[neighbour] {
                    levels[neighbour] = incoming;
                    if incoming > 1 {
                        pending[incoming as usize].push(neighbour);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_decays_and_cannot_enter_an_opaque_block() {
        let source = WIDTH * 5 + RADIUS as usize;
        let mut filters = vec![0; PLANE];
        filters[source - 1] = 15;
        let mut levels = vec![0; PLANE];
        levels[source] = 15;
        propagate(&filters, &mut levels);

        assert_eq!(levels[source + 1], 14);
        assert_eq!(levels[source + 14], 1);
        assert_eq!(levels[source + 15], 0);
        assert_eq!(levels[source - 1], 0);
        assert_eq!(levels[source - 2], 11);
    }
}
