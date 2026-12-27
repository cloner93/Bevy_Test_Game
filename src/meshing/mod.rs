//! Asynchronous voxel meshing with face culling and per-vertex ambient occlusion.
//!
//! Each dirty chunk snapshots its `3x3x3` neighborhood via cheap `Arc` clones
//! and builds its mesh on [`AsyncComputeTaskPool`] so the main render thread
//! never stalls during exploration or block edits.

pub mod geometry;
pub mod neighborhood;

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use futures_lite::future::{block_on, poll_once};

use crate::blocks::BlockRegistry;
use crate::blocks::textures::BlockTextureAtlas;
use crate::core::{GameSet, RegenerateWorld};
use crate::world::{VoxelWorld, chunk_to_world_origin, world_to_chunk_pos};

pub use geometry::build_chunk_mesh;
pub use neighborhood::ChunkNeighborhood;

/// Maximum number of dirty chunk meshes dispatched to worker threads per frame.
const MAX_MESH_TASKS_PER_FRAME: usize = 8;

/// Marker component attached to every rendered chunk mesh entity.
#[derive(Component, Copy, Clone, Debug)]
pub struct ChunkMeshMarker(pub IVec3);

/// Shared vertex-colored PBR material used across all chunk meshes.
#[derive(Resource, Clone)]
pub struct VoxelMaterial(pub Handle<StandardMaterial>);

/// Resource tracking in-flight background mesh compilation tasks.
#[derive(Resource, Default)]
pub struct PendingMeshTasks {
    tasks: HashMap<IVec3, Task<Option<Mesh>>>,
}

impl PendingMeshTasks {
    /// Cancels and drops all in-flight mesh build tasks.
    pub fn clear(&mut self) {
        self.tasks.clear();
    }
}

fn setup_voxel_material(
    mut commands: Commands,
    atlas: Res<BlockTextureAtlas>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let handle = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(atlas.atlas_handle.clone()),
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 0.88,
        reflectance: 0.14,
        ..default()
    });
    commands.insert_resource(VoxelMaterial(handle));
}

fn dispatch_mesh_tasks(
    mut world: ResMut<VoxelWorld>,
    registry: Res<BlockRegistry>,
    mut pending: ResMut<PendingMeshTasks>,
    viewer_q: Query<&GlobalTransform, With<crate::player::Player>>,
) {
    let center = viewer_q
        .single()
        .map(|tf| world_to_chunk_pos(tf.translation().floor().as_ivec3()))
        .unwrap_or(IVec3::ZERO);

    let batch = world.pop_closest_dirty_chunks(center, MAX_MESH_TASKS_PER_FRAME);
    if batch.is_empty() {
        return;
    }

    let pool = AsyncComputeTaskPool::get();
    for chunk_pos in batch {
        let Some(neighborhood) = ChunkNeighborhood::from_world(&world, chunk_pos) else {
            continue;
        };
        let reg = registry.clone();
        let task = pool.spawn(async move { build_chunk_mesh(chunk_pos, &neighborhood, &reg) });
        pending.tasks.insert(chunk_pos, task);
    }
}

fn apply_finished_meshes(
    mut commands: Commands,
    mut world: ResMut<VoxelWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<VoxelMaterial>,
    mut pending: ResMut<PendingMeshTasks>,
    mut mesh_q: Query<&mut Mesh3d, With<ChunkMeshMarker>>,
) {
    let mut finished = Vec::new();
    pending.tasks.retain(|&pos, task| {
        if let Some(mesh_opt) = block_on(poll_once(task)) {
            finished.push((pos, mesh_opt));
            false
        } else {
            true
        }
    });

    for (pos, mesh_opt) in finished {
        if !world.has_chunk(pos) {
            continue;
        }

        match mesh_opt {
            Some(mesh) => {
                let handle = meshes.add(mesh);
                if let Some(entity) = world.get_chunk_entity(pos)
                    && let Ok(mut mesh_comp) = mesh_q.get_mut(entity)
                {
                    mesh_comp.0 = handle;
                    continue;
                }
                let entity = commands
                    .spawn((
                        ChunkMeshMarker(pos),
                        Mesh3d(handle),
                        MeshMaterial3d(material.0.clone()),
                        Transform::from_translation(chunk_to_world_origin(pos)),
                    ))
                    .id();
                world.set_chunk_entity(pos, entity);
            }
            None => {
                if let Some(entity) = world.remove_chunk_entity(pos) {
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}

fn on_regenerate_world(
    _trigger: On<RegenerateWorld>,
    mut pending: ResMut<PendingMeshTasks>,
) {
    pending.clear();
}

/// Plugin managing voxel material setup and asynchronous chunk meshing.
pub struct MeshingPlugin;

impl Plugin for MeshingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingMeshTasks>()
            .add_observer(on_regenerate_world)
            .add_systems(Startup, setup_voxel_material)
            .add_systems(
                Update,
                (dispatch_mesh_tasks, apply_finished_meshes)
                    .chain()
                    .in_set(GameSet::Meshing),
            );
    }
}
