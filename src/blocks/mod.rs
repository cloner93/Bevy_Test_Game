//! Block identifiers, metadata definitions, and the global block registry.
//!
//! Keeping block properties in a data-driven [`BlockRegistry`] resource decouples
//! gameplay rules, meshing, and terrain generation from hard-coded enums.

use bevy::prelude::*;

/// Compact two-byte identifier for a voxel block type.
///
/// Storing a `u16` per voxel keeps each `16x16x16` chunk to 8 KiB.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub struct BlockId(pub u16);

impl BlockId {
    pub const AIR: BlockId = BlockId(0);
    pub const GRASS: BlockId = BlockId(1);
    pub const DIRT: BlockId = BlockId(2);
    pub const STONE: BlockId = BlockId(3);
    pub const SAND: BlockId = BlockId(4);
    pub const WATER: BlockId = BlockId(5);
    pub const WOOD: BlockId = BlockId(6);
    pub const LEAVES: BlockId = BlockId(7);
    pub const BEDROCK: BlockId = BlockId(8);
}

/// Ordered list of blocks exposed on the player's hotbar (`1`..`7`).
pub const HOTBAR_BLOCKS: [BlockId; 7] = [
    BlockId::GRASS,
    BlockId::DIRT,
    BlockId::STONE,
    BlockId::SAND,
    BlockId::WOOD,
    BlockId::LEAVES,
    BlockId::WATER,
];

/// Static metadata describing a registered block type.
#[derive(Clone, Debug)]
pub struct BlockDefinition {
    pub id: BlockId,
    pub name: &'static str,
    /// Blocks movement and triggers AABB collision and raycast hits.
    pub is_solid: bool,
    /// Allows adjacent opaque faces to remain visible during face culling.
    pub is_transparent: bool,
    /// Whether the player can destroy this block with left-click.
    pub is_breakable: bool,
    /// Linear RGBA color used on the `+Y` face.
    pub top_color: [f32; 4],
    /// Linear RGBA color used on `±X` and `±Z` faces.
    pub side_color: [f32; 4],
    /// Linear RGBA color used on the `-Y` face.
    pub bottom_color: [f32; 4],
}

impl BlockDefinition {
    /// Returns the face tint for a block normal direction.
    #[inline]
    pub fn color_for_normal(&self, normal: IVec3) -> [f32; 4] {
        if normal.y > 0 {
            self.top_color
        } else if normal.y < 0 {
            self.bottom_color
        } else {
            self.side_color
        }
    }
}

/// Registry storing all known [`BlockDefinition`] entries indexed by [`BlockId`].
#[derive(Resource, Clone, Debug)]
pub struct BlockRegistry {
    defs: Vec<BlockDefinition>,
}

impl Default for BlockRegistry {
    fn default() -> Self {
        let mut registry = Self { defs: Vec::new() };
        registry.register_defaults();
        registry
    }
}

impl BlockRegistry {
    /// Registers a new block definition, growing the backing table if needed.
    ///
    /// Unknown gaps are filled with air-like fallback definitions so indexing
    /// remains O(1) without bounds panics.
    pub fn register(&mut self, def: BlockDefinition) {
        let idx = def.id.0 as usize;
        if idx >= self.defs.len() {
            self.defs.resize_with(idx + 1, || BlockDefinition {
                id: BlockId::AIR,
                name: "Unknown",
                is_solid: false,
                is_transparent: true,
                is_breakable: false,
                top_color: [0.0, 0.0, 0.0, 0.0],
                side_color: [0.0, 0.0, 0.0, 0.0],
                bottom_color: [0.0, 0.0, 0.0, 0.0],
            });
        }
        self.defs[idx] = def;
    }

    /// Looks up the definition for `id`, falling back to `AIR` if unregistered.
    #[inline]
    pub fn get(&self, id: BlockId) -> &BlockDefinition {
        self.defs.get(id.0 as usize).unwrap_or(&self.defs[0])
    }

    /// Returns `true` if the block acts as a solid collider and raycast target.
    #[inline]
    pub fn is_solid(&self, id: BlockId) -> bool {
        self.get(id).is_solid
    }

    /// Returns `true` if neighboring opaque faces behind this block stay visible.
    #[inline]
    pub fn is_transparent(&self, id: BlockId) -> bool {
        self.get(id).is_transparent
    }

    /// Returns `true` if the block should cast vertex ambient occlusion on neighbors.
    #[inline]
    pub fn occludes_ao(&self, id: BlockId) -> bool {
        let def = self.get(id);
        def.is_solid && !def.is_transparent
    }

    /// Number of slots currently allocated in the registry.
    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    fn register_defaults(&mut self) {
        self.register(BlockDefinition {
            id: BlockId::AIR,
            name: "Air",
            is_solid: false,
            is_transparent: true,
            is_breakable: false,
            top_color: [0.0, 0.0, 0.0, 0.0],
            side_color: [0.0, 0.0, 0.0, 0.0],
            bottom_color: [0.0, 0.0, 0.0, 0.0],
        });

        self.register(BlockDefinition {
            id: BlockId::GRASS,
            name: "Grass",
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.36, 0.68, 0.25, 1.0),
            side_color: srgb_rgba(0.45, 0.42, 0.24, 1.0),
            bottom_color: srgb_rgba(0.46, 0.31, 0.19, 1.0),
        });

        self.register(BlockDefinition {
            id: BlockId::DIRT,
            name: "Dirt",
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.48, 0.32, 0.20, 1.0),
            side_color: srgb_rgba(0.45, 0.30, 0.18, 1.0),
            bottom_color: srgb_rgba(0.40, 0.26, 0.16, 1.0),
        });

        self.register(BlockDefinition {
            id: BlockId::STONE,
            name: "Stone",
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.55, 0.56, 0.58, 1.0),
            side_color: srgb_rgba(0.50, 0.51, 0.53, 1.0),
            bottom_color: srgb_rgba(0.45, 0.46, 0.48, 1.0),
        });

        self.register(BlockDefinition {
            id: BlockId::SAND,
            name: "Sand",
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.86, 0.80, 0.55, 1.0),
            side_color: srgb_rgba(0.82, 0.76, 0.51, 1.0),
            bottom_color: srgb_rgba(0.76, 0.70, 0.47, 1.0),
        });

        self.register(BlockDefinition {
            id: BlockId::WATER,
            name: "Water",
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.18, 0.46, 0.82, 0.78),
            side_color: srgb_rgba(0.16, 0.42, 0.78, 0.78),
            bottom_color: srgb_rgba(0.12, 0.34, 0.68, 0.78),
        });

        self.register(BlockDefinition {
            id: BlockId::WOOD,
            name: "Wood",
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.62, 0.48, 0.30, 1.0),
            side_color: srgb_rgba(0.40, 0.27, 0.15, 1.0),
            bottom_color: srgb_rgba(0.55, 0.42, 0.26, 1.0),
        });

        self.register(BlockDefinition {
            id: BlockId::LEAVES,
            name: "Leaves",
            is_solid: true,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.22, 0.52, 0.20, 1.0),
            side_color: srgb_rgba(0.19, 0.47, 0.18, 1.0),
            bottom_color: srgb_rgba(0.16, 0.40, 0.15, 1.0),
        });

        self.register(BlockDefinition {
            id: BlockId::BEDROCK,
            name: "Bedrock",
            is_solid: true,
            is_transparent: false,
            is_breakable: false,
            top_color: srgb_rgba(0.22, 0.22, 0.24, 1.0),
            side_color: srgb_rgba(0.18, 0.18, 0.20, 1.0),
            bottom_color: srgb_rgba(0.14, 0.14, 0.16, 1.0),
        });
    }
}

/// Converts perceptual sRGB values to linear RGBA for vertex color attributes.
#[inline]
pub fn srgb_rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    Color::srgba(r, g, b, a).to_linear().to_f32_array()
}

/// Plugin that initializes the global [`BlockRegistry`].
pub struct BlocksPlugin;

impl Plugin for BlocksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockRegistry>();
    }
}
