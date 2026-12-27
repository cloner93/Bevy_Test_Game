//! Fixed-size voxel chunk storage and Euclidean coordinate conversion helpers.

use bevy::prelude::*;

use crate::blocks::BlockId;

/// Edge length of a cubic chunk in voxels.
pub const CHUNK_SIZE: usize = 16;
/// Signed edge length of a cubic chunk for coordinate arithmetic.
pub const CHUNK_SIZE_I32: i32 = CHUNK_SIZE as i32;
/// Total number of voxels stored in one chunk (`16 * 16 * 16 = 4096`).
pub const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE;

/// Converts a world-space voxel coordinate to its owning chunk coordinate.
///
/// Uses Euclidean division so negative coordinates map cleanly
/// (e.g., `-1` -> chunk `-1`, `-16` -> chunk `-1`, `-17` -> chunk `-2`).
#[inline]
pub fn world_to_chunk_pos(world_pos: IVec3) -> IVec3 {
    IVec3::new(
        world_pos.x.div_euclid(CHUNK_SIZE_I32),
        world_pos.y.div_euclid(CHUNK_SIZE_I32),
        world_pos.z.div_euclid(CHUNK_SIZE_I32),
    )
}

/// Converts a world-space voxel coordinate to its local `[0, 15]` coordinate
/// inside the owning chunk.
#[inline]
pub fn world_to_local_pos(world_pos: IVec3) -> UVec3 {
    UVec3::new(
        world_pos.x.rem_euclid(CHUNK_SIZE_I32) as u32,
        world_pos.y.rem_euclid(CHUNK_SIZE_I32) as u32,
        world_pos.z.rem_euclid(CHUNK_SIZE_I32) as u32,
    )
}

/// Converts a local `[0, 15]` coordinate to a flat array index.
///
/// X varies fastest, then Z, then Y — matching horizontal terrain scan order.
#[inline]
pub fn local_to_index(x: usize, y: usize, z: usize) -> usize {
    debug_assert!(x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE);
    x + z * CHUNK_SIZE + y * CHUNK_SIZE * CHUNK_SIZE
}

/// Converts a chunk coordinate to its world-space minimum corner (`Vec3`).
#[inline]
pub fn chunk_to_world_origin(chunk_pos: IVec3) -> Vec3 {
    (chunk_pos * CHUNK_SIZE_I32).as_vec3()
}

/// Converts a chunk coordinate + local coordinate back to world-space voxel coordinates.
#[inline]
pub fn chunk_local_to_world(chunk_pos: IVec3, x: usize, y: usize, z: usize) -> IVec3 {
    chunk_pos * CHUNK_SIZE_I32 + IVec3::new(x as i32, y as i32, z as i32)
}

/// Dense, flat voxel array representing one `16x16x16` chunk.
///
/// Stored on the heap inside a `Box` to avoid blowing the stack when cloning
/// or sending chunks across worker threads.
#[derive(Clone, Debug)]
pub struct ChunkData {
    voxels: Box<[BlockId; CHUNK_VOLUME]>,
    non_air_count: u16,
}

impl Default for ChunkData {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl ChunkData {
    /// Creates a chunk filled entirely with [`BlockId::AIR`].
    pub fn new_empty() -> Self {
        Self {
            voxels: Box::new([BlockId::AIR; CHUNK_VOLUME]),
            non_air_count: 0,
        }
    }

    /// Reads the block at local coordinates `(x, y, z)`.
    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        self.voxels[local_to_index(x, y, z)]
    }

    /// Writes `block` at local coordinates `(x, y, z)`.
    ///
    /// Returns `true` if the stored block actually changed.
    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: BlockId) -> bool {
        let idx = local_to_index(x, y, z);
        let prev = self.voxels[idx];
        if prev == block {
            return false;
        }
        if prev == BlockId::AIR && block != BlockId::AIR {
            self.non_air_count += 1;
        } else if prev != BlockId::AIR && block == BlockId::AIR {
            self.non_air_count -= 1;
        }
        self.voxels[idx] = block;
        true
    }

    /// Returns `true` if every voxel in this chunk is [`BlockId::AIR`].
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.non_air_count == 0
    }

    /// Number of non-air voxels currently stored in this chunk.
    #[inline]
    pub fn non_air_count(&self) -> u16 {
        self.non_air_count
    }

    /// Returns a read-only view of the raw voxel buffer (useful for persistence).
    #[inline]
    pub fn as_slice(&self) -> &[BlockId; CHUNK_VOLUME] {
        &self.voxels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_coordinate_mapping_is_euclidean() {
        assert_eq!(world_to_chunk_pos(IVec3::new(0, 0, 0)), IVec3::ZERO);
        assert_eq!(world_to_local_pos(IVec3::new(0, 0, 0)), UVec3::ZERO);

        assert_eq!(world_to_chunk_pos(IVec3::new(15, 15, 15)), IVec3::ZERO);
        assert_eq!(world_to_local_pos(IVec3::new(15, 15, 15)), UVec3::splat(15));

        assert_eq!(world_to_chunk_pos(IVec3::new(-1, -1, -1)), IVec3::splat(-1));
        assert_eq!(world_to_local_pos(IVec3::new(-1, -1, -1)), UVec3::splat(15));

        assert_eq!(
            world_to_chunk_pos(IVec3::new(-16, -16, -16)),
            IVec3::splat(-1)
        );
        assert_eq!(world_to_local_pos(IVec3::new(-16, -16, -16)), UVec3::ZERO);

        assert_eq!(
            world_to_chunk_pos(IVec3::new(-17, 16, -33)),
            IVec3::new(-2, 1, -3)
        );
        assert_eq!(
            world_to_local_pos(IVec3::new(-17, 16, -33)),
            UVec3::new(15, 0, 15)
        );
    }

    #[test]
    fn chunk_data_tracks_non_air_count() {
        let mut chunk = ChunkData::new_empty();
        assert!(chunk.is_empty());
        assert_eq!(chunk.non_air_count(), 0);

        assert!(chunk.set(3, 4, 5, BlockId::STONE));
        assert!(!chunk.set(3, 4, 5, BlockId::STONE));
        assert_eq!(chunk.get(3, 4, 5), BlockId::STONE);
        assert_eq!(chunk.non_air_count(), 1);
        assert!(!chunk.is_empty());

        // Replacing non-air with another non-air keeps count stable.
        assert!(chunk.set(3, 4, 5, BlockId::DIRT));
        assert_eq!(chunk.non_air_count(), 1);

        // Clearing back to air resets emptiness.
        assert!(chunk.set(3, 4, 5, BlockId::AIR));
        assert!(chunk.is_empty());
        assert_eq!(chunk.non_air_count(), 0);
    }
}
