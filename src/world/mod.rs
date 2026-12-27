//! Pure voxel world state decoupled from rendering and mesh generation.
//!
//! Chunks are stored inside `Arc<ChunkData>` so async meshing tasks can take
//! cheap O(1) copy-on-write snapshots of a chunk and all 26 neighbors without
//! copying voxel buffers on the main thread.

pub mod chunk;
pub mod persistence;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::prelude::*;

use crate::blocks::BlockId;
use crate::core::RegenerateWorld;
pub use chunk::{
    CHUNK_SIZE, CHUNK_SIZE_I32, CHUNK_VOLUME, ChunkData, chunk_local_to_world,
    chunk_to_world_origin, local_to_index, world_to_chunk_pos, world_to_local_pos,
};
pub use persistence::{ActiveChunkStorage, ChunkStorage, InMemoryChunkStorage};

/// The 6 cardinal unit neighbor offsets.
pub const CARDINAL_OFFSETS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Authoritative in-memory voxel world state.
#[derive(Resource, Default)]
pub struct VoxelWorld {
    chunks: HashMap<IVec3, Arc<ChunkData>>,
    chunk_entities: HashMap<IVec3, Entity>,
    dirty_chunks: HashSet<IVec3>,
    modified_chunks: HashSet<IVec3>,
}

impl VoxelWorld {
    /// Reads the block at `world_pos`, returning [`BlockId::AIR`] if unloaded.
    pub fn get_block(&self, world_pos: IVec3) -> BlockId {
        let chunk_pos = world_to_chunk_pos(world_pos);
        let Some(chunk) = self.chunks.get(&chunk_pos) else {
            return BlockId::AIR;
        };
        let local = world_to_local_pos(world_pos);
        chunk.get(local.x as usize, local.y as usize, local.z as usize)
    }

    /// Sets the block at `world_pos` and marks affected chunks dirty for remeshing.
    ///
    /// Returns `true` if the chunk was loaded and the voxel value changed.
    /// When editing a boundary voxel (`0` or `15`), adjacent loaded chunks are
    /// also marked dirty so face culling and smooth ambient occlusion update
    /// seamlessly across chunk borders.
    pub fn set_block(&mut self, world_pos: IVec3, block: BlockId) -> bool {
        let chunk_pos = world_to_chunk_pos(world_pos);
        let local = world_to_local_pos(world_pos);

        let Some(chunk_arc) = self.chunks.get_mut(&chunk_pos) else {
            return false;
        };

        let chunk = Arc::make_mut(chunk_arc);
        if !chunk.set(local.x as usize, local.y as usize, local.z as usize, block) {
            return false;
        }

        self.dirty_chunks.insert(chunk_pos);
        self.modified_chunks.insert(chunk_pos);

        // Mark cardinal and diagonal neighbor chunks if touching faces/edges/corners.
        let dx = axis_boundary_step(local.x);
        let dy = axis_boundary_step(local.y);
        let dz = axis_boundary_step(local.z);

        let mut offsets_x = [0, 0];
        let nx = if dx != 0 {
            offsets_x[1] = dx;
            2
        } else {
            1
        };
        let mut offsets_y = [0, 0];
        let ny = if dy != 0 {
            offsets_y[1] = dy;
            2
        } else {
            1
        };
        let mut offsets_z = [0, 0];
        let nz = if dz != 0 {
            offsets_z[1] = dz;
            2
        } else {
            1
        };

        for &ox in &offsets_x[..nx] {
            for &oy in &offsets_y[..ny] {
                for &oz in &offsets_z[..nz] {
                    if ox == 0 && oy == 0 && oz == 0 {
                        continue;
                    }
                    let neighbor = chunk_pos + IVec3::new(ox, oy, oz);
                    if self.chunks.contains_key(&neighbor) {
                        self.dirty_chunks.insert(neighbor);
                    }
                }
            }
        }

        true
    }

    /// Inserts a chunk and marks it plus its loaded neighbors dirty.
    pub fn insert_chunk(&mut self, chunk_pos: IVec3, data: ChunkData) {
        self.chunks.insert(chunk_pos, Arc::new(data));
        self.dirty_chunks.insert(chunk_pos);
        self.modified_chunks.insert(chunk_pos);

        for oz in -1..=1 {
            for oy in -1..=1 {
                for ox in -1..=1 {
                    if ox == 0 && oy == 0 && oz == 0 {
                        continue;
                    }
                    let neighbor = chunk_pos + IVec3::new(ox, oy, oz);
                    if self.chunks.contains_key(&neighbor) {
                        self.dirty_chunks.insert(neighbor);
                    }
                }
            }
        }
    }

    /// Removes a chunk from memory and returns any associated render entity.
    pub fn remove_chunk(&mut self, chunk_pos: IVec3) -> Option<Entity> {
        self.chunks.remove(&chunk_pos);
        self.dirty_chunks.remove(&chunk_pos);
        self.modified_chunks.remove(&chunk_pos);
        self.chunk_entities.remove(&chunk_pos)
    }

    /// Returns `true` if `chunk_pos` has player edits since it was loaded.
    #[inline]
    pub fn is_modified(&self, chunk_pos: IVec3) -> bool {
        self.modified_chunks.contains(&chunk_pos)
    }

    /// Returns a cloned `Arc` reference to the chunk at `chunk_pos`, if loaded.
    #[inline]
    pub fn get_chunk_arc(&self, chunk_pos: IVec3) -> Option<Arc<ChunkData>> {
        self.chunks.get(&chunk_pos).cloned()
    }

    /// Returns `true` if the chunk at `chunk_pos` is currently loaded.
    #[inline]
    pub fn has_chunk(&self, chunk_pos: IVec3) -> bool {
        self.chunks.contains_key(&chunk_pos)
    }

    /// Iterates over all loaded chunk coordinates.
    pub fn chunk_positions(&self) -> impl Iterator<Item = &IVec3> {
        self.chunks.keys()
    }

    /// Total number of chunks currently loaded in memory.
    #[inline]
    pub fn loaded_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Number of chunks waiting to be (re)meshed.
    #[inline]
    pub fn dirty_chunk_count(&self) -> usize {
        self.dirty_chunks.len()
    }

    /// Takes up to `max_count` dirty chunks closest to `center_chunk`.
    pub fn pop_closest_dirty_chunks(&mut self, center_chunk: IVec3, max_count: usize) -> Vec<IVec3> {
        if self.dirty_chunks.is_empty() || max_count == 0 {
            return Vec::new();
        }
        let mut list: Vec<IVec3> = self.dirty_chunks.iter().copied().collect();
        list.sort_by_key(|pos| (*pos - center_chunk).length_squared());
        list.truncate(max_count);
        for pos in &list {
            self.dirty_chunks.remove(pos);
        }
        list
    }

    /// Marks an existing chunk as needing remeshing.
    pub fn mark_dirty(&mut self, chunk_pos: IVec3) {
        if self.chunks.contains_key(&chunk_pos) {
            self.dirty_chunks.insert(chunk_pos);
        self.modified_chunks.insert(chunk_pos);
        }
    }

    /// Returns the render entity associated with `chunk_pos`, if spawned.
    #[inline]
    pub fn get_chunk_entity(&self, chunk_pos: IVec3) -> Option<Entity> {
        self.chunk_entities.get(&chunk_pos).copied()
    }

    /// Associates a render entity with `chunk_pos`, returning any replaced entity.
    pub fn set_chunk_entity(&mut self, chunk_pos: IVec3, entity: Entity) -> Option<Entity> {
        self.chunk_entities.insert(chunk_pos, entity)
    }

    /// Removes and returns the render entity mapping for `chunk_pos`.
    pub fn remove_chunk_entity(&mut self, chunk_pos: IVec3) -> Option<Entity> {
        self.chunk_entities.remove(&chunk_pos)
    }

    /// Clears all loaded chunks, dirty flags, and returns all spawned chunk entities to despawn.
    pub fn clear_all_chunks(&mut self) -> Vec<Entity> {
        self.chunks.clear();
        self.dirty_chunks.clear();
        self.modified_chunks.clear();
        self.chunk_entities.drain().map(|(_, e)| e).collect()
    }
}

#[inline]
fn axis_boundary_step(local: u32) -> i32 {
    if local == 0 {
        -1
    } else if local == (CHUNK_SIZE as u32) - 1 {
        1
    } else {
        0
    }
}

fn on_regenerate_world(
    _trigger: On<RegenerateWorld>,
    mut commands: Commands,
    mut world: ResMut<VoxelWorld>,
    storage: Res<ActiveChunkStorage>,
) {
    storage.0.clear();
    for entity in world.clear_all_chunks() {
        commands.entity(entity).despawn();
    }
}

/// Plugin initializing the [`VoxelWorld`] resource, [`ActiveChunkStorage`], and regeneration observer.
pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VoxelWorld>()
            .init_resource::<ActiveChunkStorage>()
            .add_observer(on_regenerate_world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_block_marks_boundary_neighbors_dirty() {
        let mut world = VoxelWorld::default();
        let origin = IVec3::ZERO;
        let neg_x = IVec3::NEG_X;
        let pos_y = IVec3::Y;

        world.insert_chunk(origin, ChunkData::new_empty());
        world.insert_chunk(neg_x, ChunkData::new_empty());
        world.insert_chunk(pos_y, ChunkData::new_empty());

        // Clear initial dirty flags from insert_chunk.
        world.pop_closest_dirty_chunks(origin, 16);
        assert_eq!(world.dirty_chunk_count(), 0);

        // Editing local (0, 15, 5) touches -X and +Y boundaries.
        assert!(world.set_block(IVec3::new(0, 15, 5), BlockId::STONE));
        let dirty: HashSet<IVec3> = world
            .pop_closest_dirty_chunks(origin, 16)
            .into_iter()
            .collect();

        assert!(dirty.contains(&origin));
        assert!(dirty.contains(&neg_x));
        assert!(dirty.contains(&pos_y));
        assert_eq!(dirty.len(), 3);
    }

    #[test]
    fn clear_all_chunks_resets_world_and_returns_entities() {
        let mut world = VoxelWorld::default();
        world.insert_chunk(IVec3::ZERO, ChunkData::new_empty());
        world.insert_chunk(IVec3::X, ChunkData::new_empty());
        let e1 = Entity::from_bits(10);
        let e2 = Entity::from_bits(20);
        world.set_chunk_entity(IVec3::ZERO, e1);
        world.set_chunk_entity(IVec3::X, e2);

        let mut removed = world.clear_all_chunks();
        removed.sort_by_key(|e| e.to_bits());

        assert_eq!(removed, vec![e1, e2]);
        assert_eq!(world.loaded_chunk_count(), 0);
        assert_eq!(world.dirty_chunk_count(), 0);
        assert!(world.get_chunk_entity(IVec3::ZERO).is_none());
    }
}
