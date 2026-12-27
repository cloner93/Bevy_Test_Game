//! Lightweight `3x3x3` chunk neighborhood snapshot for cross-chunk face culling and AO.

use std::sync::Arc;

use bevy::prelude::*;

use crate::blocks::BlockId;
use crate::world::{CHUNK_SIZE_I32, ChunkData, VoxelWorld};

/// Lightweight `3x3x3` neighborhood snapshot for seamless cross-chunk culling & AO.
#[derive(Clone)]
pub struct ChunkNeighborhood {
    center_pos: IVec3,
    /// Indexed as `(dx + 1) + (dy + 1) * 3 + (dz + 1) * 9`.
    chunks: [Option<Arc<ChunkData>>; 27],
}

impl ChunkNeighborhood {
    /// Captures O(1) `Arc` clones of `center_pos` and its 26 surrounding chunks.
    pub fn from_world(world: &VoxelWorld, center_pos: IVec3) -> Option<Self> {
        if !world.has_chunk(center_pos) {
            return None;
        }
        let mut chunks: [Option<Arc<ChunkData>>; 27] = std::array::from_fn(|_| None);
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let idx = Self::slot_index(dx, dy, dz);
                    chunks[idx] = world.get_chunk_arc(center_pos + IVec3::new(dx, dy, dz));
                }
            }
        }
        Some(Self { center_pos, chunks })
    }

    /// Creates a neighborhood containing only a single isolated chunk (handy for tests).
    pub fn single(center_pos: IVec3, chunk: Arc<ChunkData>) -> Self {
        let mut chunks: [Option<Arc<ChunkData>>; 27] = std::array::from_fn(|_| None);
        chunks[Self::slot_index(0, 0, 0)] = Some(chunk);
        Self { center_pos, chunks }
    }

    #[inline]
    fn slot_index(dx: i32, dy: i32, dz: i32) -> usize {
        ((dx + 1) + (dy + 1) * 3 + (dz + 1) * 9) as usize
    }

    #[inline]
    pub fn center_chunk(&self) -> Option<&ChunkData> {
        self.chunks[Self::slot_index(0, 0, 0)].as_deref()
    }

    /// Reads a block at coordinates relative to the center chunk origin (`[-16, 31]`).
    #[inline]
    pub fn get_local(&self, x: i32, y: i32, z: i32) -> BlockId {
        let cx = x.div_euclid(CHUNK_SIZE_I32);
        let cy = y.div_euclid(CHUNK_SIZE_I32);
        let cz = z.div_euclid(CHUNK_SIZE_I32);
        if !(-1..=1).contains(&cx) || !(-1..=1).contains(&cy) || !(-1..=1).contains(&cz) {
            return BlockId::AIR;
        }
        let Some(chunk) = self.chunks[Self::slot_index(cx, cy, cz)].as_deref() else {
            return BlockId::AIR;
        };
        let lx = x.rem_euclid(CHUNK_SIZE_I32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE_I32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE_I32) as usize;
        chunk.get(lx, ly, lz)
    }

    #[inline]
    pub fn center_pos(&self) -> IVec3 {
        self.center_pos
    }
}
