//! Asynchronous chunk streaming, task polling, and regeneration lifecycle.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use futures_lite::future::{block_on, poll_once};

use crate::core::RegenerateWorld;
use crate::world::{ActiveChunkStorage, ChunkData, VoxelWorld, world_to_chunk_pos};
use crate::worldgen::{ActiveGenerator, DefaultTerrainGenerator, WorldGenConfig};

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
pub(super) fn stream_chunks_around_player(
    mut commands: Commands,
    config: Res<WorldGenConfig>,
    generator: Res<ActiveGenerator>,
    storage: Res<ActiveChunkStorage>,
    mut world: ResMut<VoxelWorld>,
    mut pending: ResMut<PendingGenTasks>,
    viewer_q: Query<&GlobalTransform, With<crate::player::Player>>,
) {
    let Ok(viewer_tf) = viewer_q.single() else {
        return;
    };
    let center = world_to_chunk_pos(viewer_tf.translation().floor().as_ivec3());
    let unload_radius = config.render_distance + 2;

    // Unload chunks outside the retention radius, persisting any player-modified chunks first.
    let to_unload: Vec<IVec3> = world
        .chunk_positions()
        .copied()
        .filter(|pos| {
            (pos.x - center.x).abs() > unload_radius || (pos.z - center.z).abs() > unload_radius
        })
        .collect();
    for pos in to_unload {
        if world.is_modified(pos)
            && let Some(chunk_arc) = world.get_chunk_arc(pos)
        {
            let _ = storage.0.save_chunk(pos, &chunk_arc);
        }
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
        let chunk_store = Arc::clone(&storage.0);
        let task = pool.spawn(async move {
            chunk_store
                .load_chunk(pos)
                .unwrap_or_else(|| terrain_gen.generate_chunk(pos))
        });
        pending.tasks.insert(pos, task);
    }
}

/// Polls completed generation tasks and inserts finished chunks into [`VoxelWorld`].
pub(super) fn poll_generated_chunks(
    mut world: ResMut<VoxelWorld>,
    mut pending: ResMut<PendingGenTasks>,
) {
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

pub(super) fn on_regenerate_world(
    _trigger: On<RegenerateWorld>,
    config: Res<WorldGenConfig>,
    mut active_gen: ResMut<ActiveGenerator>,
    mut pending: ResMut<PendingGenTasks>,
) {
    pending.clear();
    active_gen.0 = Arc::new(DefaultTerrainGenerator::from_config(&config));
}
