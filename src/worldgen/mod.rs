//! Procedural terrain generation and asynchronous chunk streaming.
//!
//! Implement [`TerrainGenerator`] to swap in biomes, caves, or custom worlds
//! without changing the streaming or meshing pipelines.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use futures_lite::future::{block_on, poll_once};
use noise::{NoiseFn, Perlin};

use crate::blocks::BlockId;
use crate::world::{CHUNK_SIZE, CHUNK_SIZE_I32, ChunkData, VoxelWorld, world_to_chunk_pos};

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
            render_distance: 4,
            min_chunk_y: -1,
            max_chunk_y: 3,
            sea_level: 12,
            terrain_height_scale: 22.0,
            noise_frequency: 0.011,
            max_concurrent_tasks: 16,
        }
    }
}

/// Strategy trait for producing a chunk of voxel data from a chunk coordinate.
pub trait TerrainGenerator: Send + Sync + 'static {
    fn generate_chunk(&self, chunk_pos: IVec3) -> ChunkData;
}

/// Resource wrapper holding the active [`TerrainGenerator`] implementation.
#[derive(Resource, Clone)]
pub struct ActiveGenerator(pub Arc<dyn TerrainGenerator>);

/// Default multi-octave Perlin terrain generator with beaches, water, and trees.
#[derive(Clone)]
pub struct DefaultTerrainGenerator {
    perlin: Perlin,
    detail_perlin: Perlin,
    seed: u32,
    sea_level: i32,
    height_scale: f64,
    frequency: f64,
}

impl DefaultTerrainGenerator {
    pub fn new(seed: u32, sea_level: i32, height_scale: f32, frequency: f32) -> Self {
        Self {
            perlin: Perlin::new(seed),
            detail_perlin: Perlin::new(seed.wrapping_add(1337)),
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

    /// Computes the deterministic terrain surface height at world `(wx, wz)`.
    pub fn surface_height(&self, wx: i32, wz: i32) -> i32 {
        let fx = wx as f64;
        let fz = wz as f64;

        // Multi-octave fractional Brownian motion for rolling hills & valleys.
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

        let ridge = self.detail_perlin.get([fx * 0.035, fz * 0.035]) * 4.0;
        let height = self.sea_level as f64 + 6.0 + elevation * self.height_scale + ridge;
        height.round() as i32
    }

    fn try_place_tree(&self, chunk: &mut ChunkData, chunk_pos: IVec3, lx: usize, lz: usize) {
        // Keep canopies fully inside the chunk interior in the MVP so trees never clip at borders.
        if !(2..CHUNK_SIZE - 2).contains(&lx) || !(2..CHUNK_SIZE - 2).contains(&lz) {
            return;
        }

        let wx = chunk_pos.x * CHUNK_SIZE_I32 + lx as i32;
        let wz = chunk_pos.z * CHUNK_SIZE_I32 + lz as i32;

        // Sparse deterministic hash for tree placement.
        let hash = position_hash(wx, wz, self.seed);
        if !hash.is_multiple_of(89) {
            return;
        }

        let surface = self.surface_height(wx, wz);
        if surface <= self.sea_level + 2 {
            return;
        }

        // Only place if base lies in this chunk (and skip if slope is too steep).
        let base_y = surface + 1;
        let trunk_height = 4 + ((hash >> 8) % 2) as i32;
        let chunk_min_y = chunk_pos.y * CHUNK_SIZE_I32;
        let chunk_max_y = chunk_min_y + CHUNK_SIZE_I32 - 1;

        if base_y > chunk_max_y || base_y + trunk_height + 2 < chunk_min_y {
            return;
        }

        // Check nearby slopes so trees do not float awkwardly.
        let h_px = self.surface_height(wx + 1, wz);
        let h_nx = self.surface_height(wx - 1, wz);
        let h_pz = self.surface_height(wx, wz + 1);
        let h_nz = self.surface_height(wx, wz - 1);
        if (h_px - surface).abs() > 2
            || (h_nx - surface).abs() > 2
            || (h_pz - surface).abs() > 2
            || (h_nz - surface).abs() > 2
        {
            return;
        }

        // Leaves canopy (3 layers).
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
                    // Trim outer corners for a rounded canopy.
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

        // Trunk placed after leaves so wood overwrites center leaf cells.
        for dy in 0..trunk_height {
            let wy = base_y + dy;
            if wy >= chunk_min_y && wy <= chunk_max_y {
                let ly = (wy - chunk_min_y) as usize;
                chunk.set(lx, ly, lz, BlockId::WOOD);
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
        let bedrock_y = -CHUNK_SIZE_I32;

        for lz in 0..CHUNK_SIZE {
            let wz = origin_z + lz as i32;
            for lx in 0..CHUNK_SIZE {
                let wx = origin_x + lx as i32;
                let surface = self.surface_height(wx, wz);

                for ly in 0..CHUNK_SIZE {
                    let wy = origin_y + ly as i32;
                    let block = if wy <= bedrock_y {
                        BlockId::BEDROCK
                    } else if wy > surface {
                        if wy <= self.sea_level {
                            BlockId::WATER
                        } else {
                            BlockId::AIR
                        }
                    } else if wy == surface {
                        if surface <= self.sea_level + 1 {
                            BlockId::SAND
                        } else {
                            BlockId::GRASS
                        }
                    } else if wy >= surface - 3 {
                        if surface <= self.sea_level + 1 {
                            BlockId::SAND
                        } else {
                            BlockId::DIRT
                        }
                    } else {
                        BlockId::STONE
                    };

                    if block != BlockId::AIR {
                        chunk.set(lx, ly, lz, block);
                    }
                }
            }
        }

        // Second pass for deterministic trees.
        for lz in 2..CHUNK_SIZE - 2 {
            for lx in 2..CHUNK_SIZE - 2 {
                self.try_place_tree(&mut chunk, chunk_pos, lx, lz);
            }
        }

        chunk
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
        .filter(|pos| (pos.x - center.x).abs() > unload_radius || (pos.z - center.z).abs() > unload_radius)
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

        // Compute max height spread across a grid of sample columns.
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
}
