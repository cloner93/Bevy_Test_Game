//! Player hotbar and inventory foundation.

use bevy::prelude::*;

use crate::blocks::BlockId;

/// Ordered default blocks exposed on the player's hotbar (`1`..`9`).
pub const HOTBAR_BLOCKS: [BlockId; 9] = [
    BlockId::GRASS,
    BlockId::DIRT,
    BlockId::STONE,
    BlockId::SAND,
    BlockId::WOOD,
    BlockId::LEAVES,
    BlockId::WATER,
    BlockId::RUIN_BRICK,
    BlockId::CRYSTAL,
];

/// Mutable player hotbar storing whichever 9 materials are currently equipped.
#[derive(Resource, Clone, Debug)]
pub struct PlayerHotbar {
    pub slots: [BlockId; 9],
}

impl Default for PlayerHotbar {
    fn default() -> Self {
        Self {
            slots: HOTBAR_BLOCKS,
        }
    }
}

impl PlayerHotbar {
    /// Returns the block equipped in `slot` (clamped to valid range).
    #[inline]
    pub fn get(&self, slot: usize) -> BlockId {
        self.slots[slot.min(self.slots.len() - 1)]
    }

    /// Returns the first hotbar slot currently holding `block_id`, if any.
    pub fn find_slot(&self, block_id: BlockId) -> Option<usize> {
        self.slots.iter().position(|&b| b == block_id)
    }

    /// Equips `block_id` into `active_slot`, or returns its existing slot if already equipped.
    pub fn equip_or_select(&mut self, active_slot: usize, block_id: BlockId) -> usize {
        if let Some(existing) = self.find_slot(block_id) {
            return existing;
        }
        let idx = active_slot.min(self.slots.len() - 1);
        self.slots[idx] = block_id;
        idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotbar_equip_or_select_reuses_existing_slot_or_replaces_active() {
        let mut hotbar = PlayerHotbar::default();
        assert_eq!(hotbar.equip_or_select(0, BlockId::STONE), 2);
        assert_eq!(hotbar.equip_or_select(3, BlockId::SNOW), 3);
        assert_eq!(hotbar.get(3), BlockId::SNOW);
    }
}
