//! Cross-module observer events and buffered domain messages.

use bevy::prelude::*;

use crate::blocks::BlockId;

/// Triggered to rebuild the world with the current [`WorldGenConfig`](crate::worldgen::WorldGenConfig).
///
/// Observed independently by world storage, terrain streaming, meshing,
/// player positioning, and exploration so UI layers never reach into subsystem internals.
#[derive(Event, Copy, Clone, Debug)]
pub struct RegenerateWorld;

/// Triggered to safely relocate the player above surface/sea level at `target_xz`.
#[derive(Event, Copy, Clone, Debug)]
pub struct TeleportPlayer {
    pub target_xz: Vec2,
}

/// Emitted whenever a voxel block is modified by gameplay interaction.
///
/// Serves as an extensible hook for future audio, particles, persistence, and networking.
#[derive(Message, Copy, Clone, Debug)]
pub struct BlockChanged {
    pub pos: IVec3,
    pub old: BlockId,
    pub new: BlockId,
}

/// Emitted when external state changes require redrawing the minimap/world map textures.
#[derive(Message, Copy, Clone, Debug)]
pub struct ExplorationDirty;
