//! Pluggable chunk persistence seam (`ChunkStorage`) and default in-memory implementation.
//!
//! Modified chunks are saved on unload and restored before procedural generation on reload,
//! so player edits persist across travel. Disk or database backends can be swapped in later
//! by replacing [`ActiveChunkStorage`] with a custom [`ChunkStorage`] implementation.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use bevy::prelude::*;

use crate::world::ChunkData;

/// Storage backend trait for loading and saving player-modified voxel chunks.
pub trait ChunkStorage: Send + Sync + 'static {
    /// Attempts to load a previously saved chunk at `pos`.
    fn load_chunk(&self, pos: IVec3) -> Option<ChunkData>;

    /// Persists a modified chunk at `pos`.
    fn save_chunk(&self, pos: IVec3, data: &ChunkData) -> Result<(), String>;

    /// Clears all persisted chunks (invoked on world regeneration).
    fn clear(&self);
}

/// Default zero-dependency in-memory chunk store preserving edits across chunk unloads.
#[derive(Default)]
pub struct InMemoryChunkStorage {
    chunks: RwLock<HashMap<IVec3, ChunkData>>,
}

impl ChunkStorage for InMemoryChunkStorage {
    fn load_chunk(&self, pos: IVec3) -> Option<ChunkData> {
        self.chunks
            .read()
            .ok()
            .and_then(|map| map.get(&pos).cloned())
    }

    fn save_chunk(&self, pos: IVec3, data: &ChunkData) -> Result<(), String> {
        let mut map = self
            .chunks
            .write()
            .map_err(|_| "chunk storage lock poisoned".to_string())?;
        map.insert(pos, data.clone());
        Ok(())
    }

    fn clear(&self) {
        if let Ok(mut map) = self.chunks.write() {
            map.clear();
        }
    }
}

/// Resource wrapper holding the active [`ChunkStorage`] backend.
#[derive(Resource, Clone)]
pub struct ActiveChunkStorage(pub Arc<dyn ChunkStorage>);

impl Default for ActiveChunkStorage {
    fn default() -> Self {
        Self(Arc::new(InMemoryChunkStorage::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockId;

    #[test]
    fn modified_chunk_round_trips_through_chunk_storage() {
        let storage = InMemoryChunkStorage::default();
        let pos = IVec3::new(3, 1, -2);
        assert!(storage.load_chunk(pos).is_none());

        let mut chunk = ChunkData::new_empty();
        chunk.set(7, 8, 9, BlockId::CRYSTAL);
        storage.save_chunk(pos, &chunk).expect("save must succeed");

        let loaded = storage.load_chunk(pos).expect("saved chunk must reload");
        assert_eq!(loaded.get(7, 8, 9), BlockId::CRYSTAL);

        storage.clear();
        assert!(storage.load_chunk(pos).is_none());
    }
}
