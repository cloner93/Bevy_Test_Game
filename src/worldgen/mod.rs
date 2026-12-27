//! Procedural terrain generation with biomes, 3D caves, ores, landmarks, and async streaming.
//!
//! Implement [`TerrainGenerator`] to swap in custom worlds without changing
//! the streaming, meshing, or exploration pipelines.

pub mod biomes;
pub mod structures;

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use futures_lite::future::{block_on, poll_once};
use noise::{NoiseFn, Perlin};

use crate::blocks::BlockId;
use crate::world::{CHUNK_SIZE, CHUNK_SIZE_I32, ChunkData, VoxelWorld, world_to_chunk_pos};
pub use biomes::{Biome, BiomeSample, BiomeSampler};
pub use structures::{
    LANDMARK_MAX_RADIUS, Landmark, LandmarkKind, POI_REGION_SIZE, landmark_for_region,
    stamp_landmark_into_chunk,
};

/// Configuration knobs for world generation and chunk streaming.
#[derive(Resource, Clone, Debug)]
pub struct WorldGenConfig {
    pub seed: u32,
    /// Horizontal chunk radius kept loaded around the player.
    pub render_distance: i32,
    /// Lowest chunk Y index generated.
    pub min_chunk_y: i32,
    /// Highest chunk Y index generated.
    pub max_chunk_y: i32,
    /// World Y height filled with water above the terrain surface.
    pub sea_level: i32,
    /// Amplitude multiplier for base FBM terrain elevation.
    pub terrain_height_scale: f32,
    /// Base horizontal frequency for FBM terrain noise.
    pub noise_frequency: f32,
    /// Maximum number of concurrent background chunk generation tasks.
    pub max_concurrent_tasks: usize,
}

impl Default for WorldGenConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            render_distance: 5,
            min_chunk_y: -2,
            max_chunk_y: 4,
            sea_level: 12,
            terrain_height_scale: 22.0,
            noise_frequency: 0.011,
            max_concurrent_tasks: 16,
        }
    }
}

/// Strategy trait for producing chunk voxels and read-only world exploration queries.
pub trait TerrainGenerator: Send + Sync + 'static {
    fn generate_chunk(&self, chunk_pos: IVec3) -> ChunkData;
    fn surface_height(&self, wx: i32, wz: i32) -> i32;
    fn biome_at(&self, wx: i32, wz: i32) -> Biome;
    fn map_surface_sample(&self, wx: i32, wz: i32) -> (i32, BlockId, Biome);
    fn landmarks_in_bounds(&self, min_xz: IVec2, max_xz: IVec2) -> Vec<Landmark>;
}

/// Resource wrapper holding the active [`TerrainGenerator`] implementation.
#[derive(Resource, Clone)]
pub struct ActiveGenerator(pub Arc<dyn TerrainGenerator>);

/// Multi-biome Perlin terrain generator with rivers, flora, real ores, 3D caves, ocean reefs, and landmarks.
#[derive(Clone)]
pub struct DefaultTerrainGenerator {
    perlin: Perlin,
    detail_perlin: Perlin,
    river_perlin: Perlin,
    cave_perlin_a: Perlin,
    cave_perlin_b: Perlin,
    ore_perlin: Perlin,
    biome_sampler: BiomeSampler,
    seed: u32,
    sea_level: i32,
    height_scale: f64,
    frequency: f64,
}

impl DefaultTerrainGenerator {
    pub fn new(seed: u32, sea_level: i32, height_scale: f32, frequency: f32) -> Self {
        Self {
            perlin: Perlin::new(seed),
            detail_perlin: Perlin::new(seed.wrapping_add(1_337)),
            river_perlin: Perlin::new(seed.wrapping_add(2_671)),
            cave_perlin_a: Perlin::new(seed.wrapping_add(4_219)),
            cave_perlin_b: Perlin::new(seed.wrapping_add(7_919)),
            ore_perlin: Perlin::new(seed.wrapping_add(9_403)),
            biome_sampler: BiomeSampler::new(seed),
            seed,
            sea_level,
            height_scale: height_scale as f64,
            frequency: frequency as f64,
        }
    }

    /// Constructs a generator directly from [`WorldGenConfig`].
    pub fn from_config(config: &WorldGenConfig) -> Self {
        Self::new(
            config.seed,
            config.sea_level,
            config.terrain_height_scale,
            config.noise_frequency,
        )
    }

    /// Computes deterministic surface height together with its biome sample.
    #[inline]
    pub fn surface_height_with_biome(&self, wx: i32, wz: i32) -> (i32, BiomeSample) {
        let fx = wx as f64;
        let fz = wz as f64;
        let sample = self.biome_sampler.sample(wx, wz);
        let (base_offset, amp_mult) = self.biome_sampler.height_modifiers(&sample);

        let mut elevation = 0.0;
        let mut amplitude = 1.0;
        let mut frequency = self.frequency;
        let mut norm = 0.0;

        for _ in 0..4 {
            elevation += self.perlin.get([fx * frequency, fz * frequency]) * amplitude;
            norm += amplitude;
            amplitude *= 0.5;
            frequency *= 2.05;
        }
        elevation /= norm;

        let ridge = self.detail_perlin.get([fx * 0.035, fz * 0.035]) * 4.0 * amp_mult;
        let mut height = self.sea_level as f64
            + 6.0
            + base_offset
            + elevation * self.height_scale * amp_mult
            + ridge;

        // Carve winding river channels across non-ocean/non-high-peak land.
        if sample.biome != Biome::Ocean && sample.biome != Biome::SnowyPeaks {
            let rv = self.river_perlin.get([fx * 0.0042, fz * 0.0042]).abs();
            if rv < 0.048 {
                let t = 1.0 - (rv / 0.048);
                let river_bed = (self.sea_level - 3) as f64;
                height = height * (1.0 - t * t) + river_bed * (t * t);
            }
        }

        (height.round() as i32, sample)
    }

    /// Computes the deterministic terrain surface height at world `(wx, wz)`.
    pub fn surface_height(&self, wx: i32, wz: i32) -> i32 {
        self.surface_height_with_biome(wx, wz).0
    }

    /// Searches outward from `(8, 8)` for a dry, non-ocean spawn point above sea level.
    pub fn find_safe_spawn(&self) -> IVec3 {
        let start_x = 8;
        let start_z = 8;
        let (h0, s0) = self.surface_height_with_biome(start_x, start_z);
        if s0.biome != Biome::Ocean && h0 > self.sea_level {
            return IVec3::new(start_x, h0 + 1, start_z);
        }

        for ring in 1_i32..=10 {
            let r = ring * 16;
            for dz in (-r..=r).step_by(16) {
                for dx in (-r..=r).step_by(16) {
                    if dx.abs() != r && dz.abs() != r {
                        continue;
                    }
                    let wx = start_x + dx;
                    let wz = start_z + dz;
                    let (h, s) = self.surface_height_with_biome(wx, wz);
                    if s.biome != Biome::Ocean && h > self.sea_level {
                        return IVec3::new(wx, h + 1, wz);
                    }
                }
            }
        }

        IVec3::new(start_x, h0.max(self.sea_level) + 1, start_z)
    }

    #[inline]
    fn top_block_for_column(&self, surface: i32, biome: Biome, wx: i32, wz: i32) -> BlockId {
        if surface < self.sea_level {
            return if biome == Biome::SnowyPeaks {
                BlockId::ICE
            } else {
                BlockId::WATER
            };
        }

        match biome {
            Biome::Desert => BlockId::SAND,
            Biome::SnowyPeaks => {
                if surface >= self.sea_level + 14 {
                    BlockId::SNOW
                } else if surface >= self.sea_level + 9 {
                    BlockId::STONE
                } else if surface <= self.sea_level + 1 {
                    BlockId::SAND
                } else {
                    BlockId::GRASS
                }
            }
            Biome::Swamp => {
                let h = position_hash(wx, wz, self.seed.wrapping_add(515));
                if surface <= self.sea_level + 1 {
                    if h.is_multiple_of(3) {
                        BlockId::CLAY
                    } else {
                        BlockId::MOSS_STONE
                    }
                } else if h.is_multiple_of(5) {
                    BlockId::MOSS_STONE
                } else {
                    BlockId::GRASS
                }
            }
            Biome::Ocean => {
                if surface <= self.sea_level {
                    BlockId::WATER
                } else {
                    BlockId::SAND
                }
            }
            Biome::Plains | Biome::Forest => {
                if surface <= self.sea_level + 1 {
                    BlockId::SAND
                } else {
                    BlockId::GRASS
                }
            }
        }
    }

    #[inline]
    fn column_block(
        &self,
        wy: i32,
        surface: i32,
        biome: Biome,
        wx: i32,
        wz: i32,
        bedrock_y: i32,
    ) -> BlockId {
        if wy <= bedrock_y {
            return BlockId::BEDROCK;
        }
        if wy > surface {
            return if wy <= self.sea_level {
                if biome == Biome::SnowyPeaks && wy == self.sea_level {
                    BlockId::ICE
                } else {
                    BlockId::WATER
                }
            } else {
                BlockId::AIR
            };
        }

        match biome {
            Biome::Desert => {
                if wy >= surface - 2 {
                    if position_hash(wx / 4, wz / 4, self.seed.wrapping_add(411)).is_multiple_of(5) {
                        BlockId::RED_SAND
                    } else {
                        BlockId::SAND
                    }
                } else if wy >= surface - 6 {
                    BlockId::SANDSTONE
                } else {
                    self.deep_rock_block(wx, wy, wz)
                }
            }
            Biome::SnowyPeaks => {
                if wy == surface {
                    self.top_block_for_column(surface, biome, wx, wz)
                } else if wy >= surface - 2 && surface >= self.sea_level + 14 {
                    BlockId::SNOW
                } else if surface >= self.sea_level + 9 {
                    self.deep_rock_block(wx, wy, wz)
                } else if wy >= surface - 3 {
                    if surface <= self.sea_level + 1 {
                        BlockId::GRAVEL
                    } else {
                        BlockId::DIRT
                    }
                } else {
                    self.deep_rock_block(wx, wy, wz)
                }
            }
            Biome::Swamp => {
                if wy == surface {
                    self.top_block_for_column(surface, biome, wx, wz)
                } else if wy >= surface - 3 {
                    BlockId::CLAY
                } else {
                    self.deep_rock_block(wx, wy, wz)
                }
            }
            Biome::Ocean => {
                if wy >= surface - 2 {
                    let h = position_hash(wx, wz, self.seed.wrapping_add(809));
                    if h.is_multiple_of(4) {
                        BlockId::GRAVEL
                    } else if h.is_multiple_of(3) {
                        BlockId::CLAY
                    } else {
                        BlockId::SAND
                    }
                } else {
                    self.deep_rock_block(wx, wy, wz)
                }
            }
            Biome::Plains | Biome::Forest => {
                if wy == surface {
                    if surface < self.sea_level - 1 {
                        BlockId::GRAVEL
                    } else {
                        self.top_block_for_column(surface, biome, wx, wz)
                    }
                } else if wy >= surface - 3 {
                    if surface <= self.sea_level + 1 {
                        BlockId::SAND
                    } else {
                        BlockId::DIRT
                    }
                } else {
                    self.deep_rock_block(wx, wy, wz)
                }
            }
        }
    }

    #[inline]
    fn deep_rock_block(&self, wx: i32, wy: i32, wz: i32) -> BlockId {
        if wy < -12 {
            let h = position_hash(wx / 3, wz / 3, (wy / 3) as u32 ^ self.seed);
            if h.is_multiple_of(5) {
                BlockId::BASALT
            } else {
                BlockId::DEEPSLATE
            }
        } else if self
            .ore_perlin
            .get([wx as f64 * 0.055, wy as f64 * 0.055, wz as f64 * 0.055])
            < -0.46
        {
            BlockId::GRANITE
        } else {
            BlockId::STONE
        }
    }

    fn try_place_vegetation(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
    ) {
        if !(2..CHUNK_SIZE - 2).contains(&lx) || !(2..CHUNK_SIZE - 2).contains(&lz) {
            return;
        }

        let wx = chunk_pos.x * CHUNK_SIZE_I32 + lx as i32;
        let wz = chunk_pos.z * CHUNK_SIZE_I32 + lz as i32;
        let (surface, sample) = self.surface_height_with_biome(wx, wz);

        let hash = position_hash(wx, wz, self.seed);
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;

        match sample.biome {
            Biome::Ocean => {
                // Underwater kelp stalks & colorful coral reefs on ocean floor.
                if surface < self.sea_level - 2 {
                    if hash.is_multiple_of(19) {
                        let kelp_h = (2 + (hash >> 8) % 4) as i32;
                        for dy in 1..=kelp_h {
                            let wy = surface + dy;
                            if wy < self.sea_level && wy >= chunk_min_y && wy <= chunk_max_y {
                                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::KELP);
                            }
                        }
                    } else if sample.temperature > -0.05 && hash.is_multiple_of(29) {
                        let coral = if (hash >> 12).is_multiple_of(2) {
                            BlockId::CORAL_PINK
                        } else {
                            BlockId::CORAL_BLUE
                        };
                        let wy = surface + 1;
                        if wy < self.sea_level && wy >= chunk_min_y && wy <= chunk_max_y {
                            chunk.set(lx, (wy - chunk_min_y) as usize, lz, coral);
                        }
                    } else if sample.temperature < -0.18 && hash.is_multiple_of(151) {
                        // Floating packed-ice iceberg in cold seas.
                        self.place_iceberg(chunk, chunk_pos, lx, lz);
                    }
                }
            }
            Biome::Desert => {
                if surface > self.sea_level + 1 && hash.is_multiple_of(97) {
                    self.place_cactus(
                        chunk,
                        chunk_pos,
                        lx,
                        lz,
                        surface + 1,
                        2 + ((hash >> 8) % 2) as i32,
                    );
                } else if surface == self.sea_level + 1 && hash.is_multiple_of(67) {
                    self.place_palm_tree(chunk, chunk_pos, lx, lz, surface, hash);
                }
            }
            Biome::SnowyPeaks => {
                if surface > self.sea_level + 1
                    && surface < self.sea_level + 24
                    && hash.is_multiple_of(73)
                {
                    self.place_spruce_tree(chunk, chunk_pos, lx, lz, surface, hash);
                }
            }
            Biome::Swamp => {
                if surface > self.sea_level + 1 && hash.is_multiple_of(59) {
                    self.place_spruce_tree(chunk, chunk_pos, lx, lz, surface, hash);
                } else if surface < self.sea_level && hash.is_multiple_of(23) {
                    // Floating lily pad on swamp water surface.
                    let wy = self.sea_level + 1;
                    if wy >= chunk_min_y && wy <= chunk_max_y {
                        chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::LILY_PAD);
                    }
                } else if surface > self.sea_level && hash.is_multiple_of(31) {
                    let wy = surface + 1;
                    if wy >= chunk_min_y && wy <= chunk_max_y {
                        chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::MUSHROOM);
                    }
                }
            }
            Biome::Forest => {
                if surface > self.sea_level + 2 && hash.is_multiple_of(37) {
                    match (hash >> 16) % 4 {
                        0 => self.place_spruce_tree(chunk, chunk_pos, lx, lz, surface, hash),
                        1 => self.place_birch_tree(chunk, chunk_pos, lx, lz, surface, hash),
                        _ => self.place_oak_tree(chunk, chunk_pos, lx, lz, surface, hash),
                    }
                } else if surface == self.sea_level + 1 && hash.is_multiple_of(17) {
                    self.place_reeds(chunk, chunk_pos, lx, lz, surface + 1);
                } else if surface > self.sea_level + 1 {
                    self.place_surface_flora(chunk, chunk_pos, lx, lz, surface + 1, hash, true);
                }
            }
            Biome::Plains => {
                if surface > self.sea_level + 2 && hash.is_multiple_of(127) {
                    if (hash >> 16).is_multiple_of(2) {
                        self.place_birch_tree(chunk, chunk_pos, lx, lz, surface, hash);
                    } else {
                        self.place_oak_tree(chunk, chunk_pos, lx, lz, surface, hash);
                    }
                } else if surface == self.sea_level + 1 && hash.is_multiple_of(19) {
                    self.place_reeds(chunk, chunk_pos, lx, lz, surface + 1);
                } else if surface == self.sea_level + 1
                    && sample.temperature > 0.08
                    && hash.is_multiple_of(79)
                {
                    self.place_palm_tree(chunk, chunk_pos, lx, lz, surface, hash);
                } else if surface > self.sea_level + 1 {
                    self.place_surface_flora(chunk, chunk_pos, lx, lz, surface + 1, hash, false);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_surface_flora(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        wy: i32,
        hash: u64,
        is_forest: bool,
    ) {
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;
        if wy < chunk_min_y || wy > chunk_max_y {
            return;
        }
        let ly = (wy - chunk_min_y) as usize;
        if chunk.get(lx, ly, lz) != BlockId::AIR {
            return;
        }
        let block = if hash.is_multiple_of(11) {
            BlockId::TALL_GRASS
        } else if hash.is_multiple_of(43) {
            BlockId::RED_FLOWER
        } else if hash.is_multiple_of(47) {
            BlockId::YELLOW_FLOWER
        } else if is_forest && hash.is_multiple_of(53) {
            BlockId::MUSHROOM
        } else {
            return;
        };
        chunk.set(lx, ly, lz, block);
    }

    fn place_reeds(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        base_y: i32,
    ) {
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;
        for dy in 0..2 {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::REEDS);
            }
        }
    }

    fn place_iceberg(&self, chunk: &mut ChunkData, chunk_pos: IVec3, lx: usize, lz: usize) {
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;
        for dy in -2_i32..=3 {
            let wy = self.sea_level + dy;
            if wy < chunk_min_y || wy > chunk_max_y {
                continue;
            }
            let r = if dy >= 2 { 1 } else { 2 };
            let ly = (wy - chunk_min_y) as usize;
            for dz in -r..=r {
                for dx in -r..=r {
                    let tx = lx as i32 + dx;
                    let tz = lz as i32 + dz;
                    if (0..CHUNK_SIZE_I32).contains(&tx) && (0..CHUNK_SIZE_I32).contains(&tz) {
                        let b = if dy == 3 {
                            BlockId::SNOW
                        } else {
                            BlockId::PACKED_ICE
                        };
                        chunk.set(tx as usize, ly, tz as usize, b);
                    }
                }
            }
        }
    }

    fn place_birch_tree(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        surface: i32,
        hash: u64,
    ) {
        let wx = chunk_pos.x * CHUNK_SIZE_I32 + lx as i32;
        let wz = chunk_pos.z * CHUNK_SIZE_I32 + lz as i32;
        let base_y = surface + 1;
        let trunk_height = 5 + ((hash >> 8) % 2) as i32;
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;

        if base_y > chunk_max_y || base_y + trunk_height + 2 < chunk_min_y {
            return;
        }
        if !self.has_gentle_slope(wx, wz, surface) {
            return;
        }

        let canopy_center = base_y + trunk_height - 1;
        for dy in -1..=2 {
            let wy = canopy_center + dy;
            if wy < chunk_min_y || wy > chunk_max_y {
                continue;
            }
            let ly = (wy - chunk_min_y) as usize;
            let radius: i32 = if dy == 2 { 1 } else { 2 };
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                        continue;
                    }
                    let tx = lx as i32 + dx;
                    let tz = lz as i32 + dz;
                    if (0..CHUNK_SIZE_I32).contains(&tx) && (0..CHUNK_SIZE_I32).contains(&tz) {
                        let (tx, tz) = (tx as usize, tz as usize);
                        if chunk.get(tx, ly, tz) == BlockId::AIR {
                            chunk.set(tx, ly, tz, BlockId::BIRCH_LEAVES);
                        }
                    }
                }
            }
        }
        for dy in 0..trunk_height {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::BIRCH_WOOD);
            }
        }
    }

    fn place_palm_tree(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        surface: i32,
        hash: u64,
    ) {
        let base_y = surface + 1;
        let trunk_height = 5 + ((hash >> 8) % 2) as i32;
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;
        if base_y > chunk_max_y || base_y + trunk_height + 2 < chunk_min_y {
            return;
        }
        for dy in 0..trunk_height {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::PALM_WOOD);
            }
        }
        // Tropical cross-shaped palm frond crown.
        let top_y = base_y + trunk_height;
        if top_y >= chunk_min_y && top_y <= chunk_max_y {
            let ly = (top_y - chunk_min_y) as usize;
            chunk.set(lx, ly, lz, BlockId::PALM_LEAVES);
            for d in -2_i32..=2 {
                let tx = lx as i32 + d;
                let tz = lz as i32 + d;
                if (0..CHUNK_SIZE_I32).contains(&tx) {
                    chunk.set(tx as usize, ly, lz, BlockId::PALM_LEAVES);
                }
                if (0..CHUNK_SIZE_I32).contains(&tz) {
                    chunk.set(lx, ly, tz as usize, BlockId::PALM_LEAVES);
                }
            }
        }
        let droop_y = top_y - 1;
        if droop_y >= chunk_min_y && droop_y <= chunk_max_y {
            let ly = (droop_y - chunk_min_y) as usize;
            for &(dx, dz) in &[(-2, 0), (2, 0), (0, -2), (0, 2)] {
                let tx = lx as i32 + dx;
                let tz = lz as i32 + dz;
                if (0..CHUNK_SIZE_I32).contains(&tx) && (0..CHUNK_SIZE_I32).contains(&tz) {
                    chunk.set(tx as usize, ly, tz as usize, BlockId::PALM_LEAVES);
                }
            }
        }
    }

    fn has_gentle_slope(&self, wx: i32, wz: i32, surface: i32) -> bool {
        let h_px = self.surface_height(wx + 1, wz);
        let h_nx = self.surface_height(wx - 1, wz);
        let h_pz = self.surface_height(wx, wz + 1);
        let h_nz = self.surface_height(wx, wz - 1);
        (h_px - surface).abs() <= 2
            && (h_nx - surface).abs() <= 2
            && (h_pz - surface).abs() <= 2
            && (h_nz - surface).abs() <= 2
    }

    fn place_cactus(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        base_y: i32,
        height: i32,
    ) {
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;
        for dy in 0..height {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::CACTUS);
            }
        }
    }

    fn place_oak_tree(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        surface: i32,
        hash: u64,
    ) {
        let wx = chunk_pos.x * CHUNK_SIZE_I32 + lx as i32;
        let wz = chunk_pos.z * CHUNK_SIZE_I32 + lz as i32;
        let base_y = surface + 1;
        let trunk_height = 4 + ((hash >> 8) % 2) as i32;
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;

        if base_y > chunk_max_y || base_y + trunk_height + 2 < chunk_min_y {
            return;
        }
        if !self.has_gentle_slope(wx, wz, surface) {
            return;
        }

        let canopy_center = base_y + trunk_height - 1;
        for dy in -1..=2 {
            let wy = canopy_center + dy;
            if wy < chunk_min_y || wy > chunk_max_y {
                continue;
            }
            let ly = (wy - chunk_min_y) as usize;
            let radius: i32 = if dy == 2 { 1 } else { 2 };
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if radius == 2 && dx.abs() == 2 && dz.abs() == 2 && dy >= 1 {
                        continue;
                    }
                    let tx = lx as i32 + dx;
                    let tz = lz as i32 + dz;
                    if (0..CHUNK_SIZE_I32).contains(&tx) && (0..CHUNK_SIZE_I32).contains(&tz) {
                        let (tx, tz) = (tx as usize, tz as usize);
                        if chunk.get(tx, ly, tz) == BlockId::AIR {
                            chunk.set(tx, ly, tz, BlockId::LEAVES);
                        }
                    }
                }
            }
        }

        for dy in 0..trunk_height {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::WOOD);
            }
        }
    }

    fn place_spruce_tree(
        &self,
        chunk: &mut ChunkData,
        chunk_pos: IVec3,
        lx: usize,
        lz: usize,
        surface: i32,
        hash: u64,
    ) {
        let wx = chunk_pos.x * CHUNK_SIZE_I32 + lx as i32;
        let wz = chunk_pos.z * CHUNK_SIZE_I32 + lz as i32;
        let base_y = surface + 1;
        let trunk_height = 6 + ((hash >> 8) % 3) as i32;
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;

        if base_y > chunk_max_y || base_y + trunk_height + 2 < chunk_min_y {
            return;
        }
        if !self.has_gentle_slope(wx, wz, surface) {
            return;
        }

        // Conical layered evergreen canopy.
        let top_y = base_y + trunk_height;
        for dy in 0..=4 {
            let wy = top_y - dy;
            if wy < chunk_min_y || wy > chunk_max_y {
                continue;
            }
            let ly = (wy - chunk_min_y) as usize;
            let radius: i32 = match dy {
                0 => 0,
                1 | 2 => 1,
                _ => 2,
            };
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                        continue;
                    }
                    let tx = lx as i32 + dx;
                    let tz = lz as i32 + dz;
                    if (0..CHUNK_SIZE_I32).contains(&tx) && (0..CHUNK_SIZE_I32).contains(&tz) {
                        let (tx, tz) = (tx as usize, tz as usize);
                        if chunk.get(tx, ly, tz) == BlockId::AIR {
                            chunk.set(tx, ly, tz, BlockId::SPRUCE_LEAVES);
                        }
                    }
                }
            }
        }

        for dy in 0..trunk_height {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                chunk.set(lx, (wy - chunk_min_y) as usize, lz, BlockId::SPRUCE_WOOD);
            }
        }
    }
}

impl TerrainGenerator for DefaultTerrainGenerator {
    fn generate_chunk(&self, chunk_pos: IVec3) -> ChunkData {
        let mut chunk = ChunkData::new_empty();
        let origin_x = chunk_pos.x * CHUNK_SIZE_I32;
        let origin_y = chunk_pos.y * CHUNK_SIZE_I32;
        let origin_z = chunk_pos.z * CHUNK_SIZE_I32;
        let bedrock_y = -2 * CHUNK_SIZE_I32 + 1;

        for lz in 0..CHUNK_SIZE {
            let wz = origin_z + lz as i32;
            for lx in 0..CHUNK_SIZE {
                let wx = origin_x + lx as i32;
                let (surface, sample) = self.surface_height_with_biome(wx, wz);
                let biome = sample.biome;

                for ly in 0..CHUNK_SIZE {
                    let wy = origin_y + ly as i32;
                    let mut block = self.column_block(wy, surface, biome, wx, wz, bedrock_y);

                    // 3D caves, gold ore veins, and glowing cave wall crystals.
                    if wy > bedrock_y + 1 && wy <= surface && block != BlockId::AIR && block != BlockId::WATER {
                        let guard_water = surface <= self.sea_level && wy >= surface - 4;
                        if !guard_water {
                            let n1 = self.cave_perlin_a.get([
                                wx as f64 * 0.038,
                                wy as f64 * 0.048,
                                wz as f64 * 0.038,
                            ]);
                            let n2 = self.cave_perlin_b.get([
                                wx as f64 * 0.038 + 41.0,
                                wy as f64 * 0.048,
                                wz as f64 * 0.038 - 29.0,
                            ]);

                            let spaghetti = n1.abs() < 0.095 && n2.abs() < 0.095 && wy < surface - 3;
                            let hillside_mouth = surface > self.sea_level + 5
                                && wy > self.sea_level + 1
                                && n1.abs() < 0.072
                                && n2.abs() < 0.072;
                            let cavern = wy < self.sea_level - 6 && n1 > 0.50;

                            if spaghetti || hillside_mouth || cavern {
                                // Deep magma pools at the bottom of deep caverns.
                                block = if wy <= bedrock_y + 5 {
                                    BlockId::LAVA
                                } else {
                                    BlockId::AIR
                                };
                            } else if matches!(
                                block,
                                BlockId::STONE | BlockId::DEEPSLATE | BlockId::BASALT | BlockId::GRANITE
                            ) && wy < self.sea_level + 4
                            {
                                let ore = self.ore_perlin.get([
                                    wx as f64 * 0.11,
                                    wy as f64 * 0.11,
                                    wz as f64 * 0.11,
                                ]);
                                let h = position_hash(wx ^ wy, wz, self.seed.wrapping_add(313));
                                if wy < self.sea_level - 5
                                    && n1.abs() < 0.13
                                    && n2.abs() < 0.13
                                    && h.is_multiple_of(13)
                                {
                                    block = BlockId::CRYSTAL;
                                } else if wy < -14 && ore > 0.67 {
                                    block = BlockId::DIAMOND_ORE;
                                } else if biome == Biome::SnowyPeaks && wy < -4 && ore > 0.66 {
                                    block = BlockId::EMERALD_ORE;
                                } else if wy < self.sea_level - 4 && ore > 0.62 {
                                    block = BlockId::GOLD_ORE;
                                } else if wy < self.sea_level && ore > 0.56 {
                                    block = if h.is_multiple_of(2) {
                                        BlockId::IRON_ORE
                                    } else {
                                        BlockId::COPPER_ORE
                                    };
                                } else if ore > 0.52 {
                                    block = BlockId::COAL_ORE;
                                } else if wy < self.sea_level - 8 && h.is_multiple_of(211) {
                                    block = BlockId::FOSSIL_STONE;
                                }
                            }
                        }
                    }

                    if block != BlockId::AIR {
                        chunk.set(lx, ly, lz, block);
                    }
                }
            }
        }

        // Cave dripstone stalactites/stalagmites & underground mushrooms pass.
        if chunk_pos.y < 0 {
            for lz in 1..CHUNK_SIZE - 1 {
                let wz = origin_z + lz as i32;
                for lx in 1..CHUNK_SIZE - 1 {
                    let wx = origin_x + lx as i32;
                    let h = position_hash(wx, wz, self.seed.wrapping_add(701));
                    if !h.is_multiple_of(11) {
                        continue;
                    }
                    for ly in 1..CHUNK_SIZE - 1 {
                        if chunk.get(lx, ly, lz) != BlockId::AIR {
                            continue;
                        }
                        let above = chunk.get(lx, ly + 1, lz);
                        let below = chunk.get(lx, ly - 1, lz);
                        if matches!(above, BlockId::STONE | BlockId::DEEPSLATE) {
                            chunk.set(lx, ly, lz, BlockId::DRIPSTONE);
                        } else if matches!(below, BlockId::STONE | BlockId::DEEPSLATE) {
                            let b = if h.is_multiple_of(33) {
                                BlockId::MUSHROOM
                            } else {
                                BlockId::DRIPSTONE
                            };
                            chunk.set(lx, ly, lz, b);
                        }
                    }
                }
            }
        }

        // Biome-aware vegetation pass.
        for lz in 2..CHUNK_SIZE - 2 {
            for lx in 2..CHUNK_SIZE - 2 {
                self.try_place_vegetation(&mut chunk, chunk_pos, lx, lz);
            }
        }

        // Cross-chunk procedural landmarks pass.
        let min_xz = IVec2::new(origin_x - LANDMARK_MAX_RADIUS, origin_z - LANDMARK_MAX_RADIUS);
        let max_xz = IVec2::new(
            origin_x + CHUNK_SIZE_I32 - 1 + LANDMARK_MAX_RADIUS,
            origin_z + CHUNK_SIZE_I32 - 1 + LANDMARK_MAX_RADIUS,
        );
        for landmark in self.landmarks_in_bounds(min_xz, max_xz) {
            stamp_landmark_into_chunk(&landmark, &mut chunk, chunk_pos);
        }

        chunk
    }

    fn surface_height(&self, wx: i32, wz: i32) -> i32 {
        self.surface_height_with_biome(wx, wz).0
    }

    fn biome_at(&self, wx: i32, wz: i32) -> Biome {
        self.biome_sampler.sample(wx, wz).biome
    }

    fn map_surface_sample(&self, wx: i32, wz: i32) -> (i32, BlockId, Biome) {
        let (surface, sample) = self.surface_height_with_biome(wx, wz);
        let top = self.top_block_for_column(surface, sample.biome, wx, wz);
        (surface.max(self.sea_level), top, sample.biome)
    }

    fn landmarks_in_bounds(&self, min_xz: IVec2, max_xz: IVec2) -> Vec<Landmark> {
        let min_rx = min_xz.x.div_euclid(POI_REGION_SIZE);
        let max_rx = max_xz.x.div_euclid(POI_REGION_SIZE);
        let min_rz = min_xz.y.div_euclid(POI_REGION_SIZE);
        let max_rz = max_xz.y.div_euclid(POI_REGION_SIZE);

        let mut results = Vec::new();
        for rz in min_rz..=max_rz {
            for rx in min_rx..=max_rx {
                if let Some(landmark) =
                    landmark_for_region(IVec2::new(rx, rz), self.seed, self.sea_level, |wx, wz| {
                        let (h, s) = self.surface_height_with_biome(wx, wz);
                        (h, s.biome)
                    })
                    && landmark.position.x >= min_xz.x
                    && landmark.position.x <= max_xz.x
                    && landmark.position.z >= min_xz.y
                    && landmark.position.z <= max_xz.y
                {
                    results.push(landmark);
                }
            }
        }
        results
    }
}

#[inline]
fn position_hash(x: i32, z: i32, seed: u32) -> u64 {
    let mut h = (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (z as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= (seed as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h
}

/// Marker resource tracking in-flight background terrain generation tasks.
#[derive(Resource, Default)]
pub struct PendingGenTasks {
    tasks: HashMap<IVec3, Task<ChunkData>>,
}

impl PendingGenTasks {
    /// Cancels and drops all in-flight terrain generation tasks.
    pub fn clear(&mut self) {
        self.tasks.clear();
    }
}

/// Schedules nearby missing chunks on [`AsyncComputeTaskPool`] and unloads far ones.
fn stream_chunks_around_player(
    mut commands: Commands,
    config: Res<WorldGenConfig>,
    generator: Res<ActiveGenerator>,
    mut world: ResMut<VoxelWorld>,
    mut pending: ResMut<PendingGenTasks>,
    viewer_q: Query<&GlobalTransform, With<crate::player::Player>>,
) {
    let Ok(viewer_tf) = viewer_q.single() else {
        return;
    };
    let center = world_to_chunk_pos(viewer_tf.translation().floor().as_ivec3());
    let unload_radius = config.render_distance + 2;

    // Unload chunks outside the retention radius.
    let to_unload: Vec<IVec3> = world
        .chunk_positions()
        .copied()
        .filter(|pos| {
            (pos.x - center.x).abs() > unload_radius || (pos.z - center.z).abs() > unload_radius
        })
        .collect();
    for pos in to_unload {
        if let Some(entity) = world.remove_chunk(pos) {
            commands.entity(entity).despawn();
        }
        pending.tasks.remove(&pos);
    }

    let available_slots = config
        .max_concurrent_tasks
        .saturating_sub(pending.tasks.len());
    if available_slots == 0 {
        return;
    }

    // Collect missing chunks inside render_distance, closest first.
    let mut candidates = Vec::new();
    for dz in -config.render_distance..=config.render_distance {
        for dx in -config.render_distance..=config.render_distance {
            if dx * dx + dz * dz > config.render_distance * config.render_distance + 1 {
                continue;
            }
            for cy in config.min_chunk_y..=config.max_chunk_y {
                let pos = IVec3::new(center.x + dx, cy, center.z + dz);
                if !world.has_chunk(pos) && !pending.tasks.contains_key(&pos) {
                    candidates.push(pos);
                }
            }
        }
    }

    if candidates.is_empty() {
        return;
    }

    candidates.sort_by_key(|pos| {
        let dx = pos.x - center.x;
        let dy = pos.y - center.y;
        let dz = pos.z - center.z;
        dx * dx + dz * dz + dy * dy
    });

    let pool = AsyncComputeTaskPool::get();
    for pos in candidates.into_iter().take(available_slots) {
        let terrain_gen = Arc::clone(&generator.0);
        let task = pool.spawn(async move { terrain_gen.generate_chunk(pos) });
        pending.tasks.insert(pos, task);
    }
}

/// Polls completed generation tasks and inserts finished chunks into [`VoxelWorld`].
fn poll_generated_chunks(mut world: ResMut<VoxelWorld>, mut pending: ResMut<PendingGenTasks>) {
    let mut finished = Vec::new();
    pending.tasks.retain(|&pos, task| {
        if let Some(chunk) = block_on(poll_once(task)) {
            finished.push((pos, chunk));
            false
        } else {
            true
        }
    });

    for (pos, chunk) in finished {
        world.insert_chunk(pos, chunk);
    }
}

/// Plugin registering procedural world generation and streaming systems.
pub struct WorldGenPlugin;

impl Plugin for WorldGenPlugin {
    fn build(&self, app: &mut App) {
        let config = WorldGenConfig::default();
        let generator = ActiveGenerator(Arc::new(DefaultTerrainGenerator::from_config(&config)));

        app.insert_resource(config)
            .insert_resource(generator)
            .init_resource::<PendingGenTasks>()
            .add_systems(Update, (stream_chunks_around_player, poll_generated_chunks).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_from_config_respects_height_scale() {
        let low_cfg = WorldGenConfig {
            terrain_height_scale: 4.0,
            ..default()
        };
        let high_cfg = WorldGenConfig {
            terrain_height_scale: 40.0,
            ..default()
        };
        let low_gen = DefaultTerrainGenerator::from_config(&low_cfg);
        let high_gen = DefaultTerrainGenerator::from_config(&high_cfg);

        let spread = |g: &DefaultTerrainGenerator| {
            let mut min_h = i32::MAX;
            let mut max_h = i32::MIN;
            for z in (0..128).step_by(8) {
                for x in (0..128).step_by(8) {
                    let h = g.surface_height(x, z);
                    min_h = min_h.min(h);
                    max_h = max_h.max(h);
                }
            }
            max_h - min_h
        };

        assert!(spread(&high_gen) > spread(&low_gen));
    }

    #[test]
    fn caves_carve_underground_air_pockets() {
        let terrain_gen = DefaultTerrainGenerator::new(42, 12, 22.0, 0.011);
        let mut air_count = 0usize;

        for cz in -2..=2 {
            for cx in -2..=2 {
                let chunk = terrain_gen.generate_chunk(IVec3::new(cx, -1, cz));
                for y in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        for x in 0..CHUNK_SIZE {
                            if chunk.get(x, y, z) == BlockId::AIR {
                                air_count += 1;
                            }
                        }
                    }
                }
            }
        }

        assert!(
            air_count > 100,
            "expected underground caves to carve air pockets, found {air_count}"
        );
    }
}
