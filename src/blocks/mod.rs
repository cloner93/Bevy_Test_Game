//! Block identifiers, metadata definitions, and the global block registry.
//!
//! Keeping block properties in a data-driven [`BlockRegistry`] resource decouples
//! gameplay rules, meshing, and terrain generation from hard-coded enums.

pub mod textures;

use bevy::prelude::*;
pub use textures::BlockTextureAtlas;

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
    pub const SNOW: BlockId = BlockId(9);
    pub const ICE: BlockId = BlockId(10);
    pub const SANDSTONE: BlockId = BlockId(11);
    pub const CACTUS: BlockId = BlockId(12);
    pub const SPRUCE_WOOD: BlockId = BlockId(13);
    pub const SPRUCE_LEAVES: BlockId = BlockId(14);
    pub const MOSS_STONE: BlockId = BlockId(15);
    pub const RUIN_BRICK: BlockId = BlockId(16);
    pub const GOLD_ORE: BlockId = BlockId(17);
    pub const CRYSTAL: BlockId = BlockId(18);
    pub const CLAY: BlockId = BlockId(19);
    pub const BEACON_CORE: BlockId = BlockId(20);
    pub const BIRCH_WOOD: BlockId = BlockId(21);
    pub const BIRCH_LEAVES: BlockId = BlockId(22);
    pub const PALM_WOOD: BlockId = BlockId(23);
    pub const PALM_LEAVES: BlockId = BlockId(24);
    pub const GRAVEL: BlockId = BlockId(25);
    pub const RED_SAND: BlockId = BlockId(26);
    pub const GRANITE: BlockId = BlockId(27);
    pub const DEEPSLATE: BlockId = BlockId(28);
    pub const BASALT: BlockId = BlockId(29);
    pub const DRIPSTONE: BlockId = BlockId(30);
    pub const COAL_ORE: BlockId = BlockId(31);
    pub const IRON_ORE: BlockId = BlockId(32);
    pub const COPPER_ORE: BlockId = BlockId(33);
    pub const DIAMOND_ORE: BlockId = BlockId(34);
    pub const EMERALD_ORE: BlockId = BlockId(35);
    pub const FOSSIL_STONE: BlockId = BlockId(36);
    pub const LAVA: BlockId = BlockId(37);
    pub const CORAL_PINK: BlockId = BlockId(38);
    pub const CORAL_BLUE: BlockId = BlockId(39);
    pub const KELP: BlockId = BlockId(40);
    pub const PACKED_ICE: BlockId = BlockId(41);
    pub const RED_FLOWER: BlockId = BlockId(42);
    pub const YELLOW_FLOWER: BlockId = BlockId(43);
    pub const TALL_GRASS: BlockId = BlockId(44);
    pub const MUSHROOM: BlockId = BlockId(45);
    pub const REEDS: BlockId = BlockId(46);
    pub const LILY_PAD: BlockId = BlockId(47);
    pub const PLANKS: BlockId = BlockId(48);
    pub const RAIL_TRACK: BlockId = BlockId(49);
    pub const LANTERN: BlockId = BlockId(50);
}

/// High-level grouping used by the in-game Material Catalog UI.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum BlockCategory {
    #[default]
    Terrain,
    Nature,
    LiquidsAndIce,
    Building,
    Treasures,
}

impl BlockCategory {
    /// Ordered list of all categories for filter tabs in the Material Catalog.
    pub const ALL: [BlockCategory; 5] = [
        BlockCategory::Terrain,
        BlockCategory::Nature,
        BlockCategory::LiquidsAndIce,
        BlockCategory::Building,
        BlockCategory::Treasures,
    ];

    /// Human-readable tab label.
    pub const fn label(self) -> &'static str {
        match self {
            BlockCategory::Terrain => "Terrain",
            BlockCategory::Nature => "Nature",
            BlockCategory::LiquidsAndIce => "Water & Ice",
            BlockCategory::Building => "Building",
            BlockCategory::Treasures => "Ores & Relics",
        }
    }

    /// Subtle accent color for category pills.
    pub const fn accent_color(self) -> Color {
        match self {
            BlockCategory::Terrain => Color::srgb(0.54, 0.78, 0.44),
            BlockCategory::Nature => Color::srgb(0.32, 0.72, 0.40),
            BlockCategory::LiquidsAndIce => Color::srgb(0.42, 0.76, 0.98),
            BlockCategory::Building => Color::srgb(0.84, 0.74, 0.56),
            BlockCategory::Treasures => Color::srgb(0.98, 0.80, 0.28),
        }
    }
}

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

/// Geometric mesh shape used when rendering a voxel block.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum BlockShape {
    /// Standard full `1x1x1` solid or liquid voxel cube.
    #[default]
    Cube,
    /// Two intersecting diagonal planes (`X`-shape) for flowers, grass, mushrooms, reeds, kelp & coral.
    CrossPlant,
    /// Thin horizontal layer resting on the block below (lily pads, mine rails).
    FlatLayer,
    /// Compact sculpted lantern body with top cap.
    Lantern,
}

/// Static metadata describing a registered block type.
#[derive(Clone, Debug)]
pub struct BlockDefinition {
    pub id: BlockId,
    pub name: &'static str,
    /// Category shown in the Material Catalog UI.
    pub category: BlockCategory,
    /// Visual 3D mesh shape (full cube, cross-plant, flat layer, or lantern).
    pub shape: BlockShape,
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
    /// Procedural texture atlas tile index for the `+Y` face (`0` = generic tinted fallback).
    pub top_tile: u16,
    /// Procedural texture atlas tile index for `±X`/`±Z` faces (`0` = generic tinted fallback).
    pub side_tile: u16,
    /// Procedural texture atlas tile index for the `-Y` face (`0` = generic tinted fallback).
    pub bottom_tile: u16,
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

    /// Returns the texture atlas tile index for a block face normal direction.
    #[inline]
    pub fn tile_for_normal(&self, normal: IVec3) -> u16 {
        if normal.y > 0 {
            self.top_tile
        } else if normal.y < 0 {
            self.bottom_tile
        } else {
            self.side_tile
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
                category: BlockCategory::Terrain,
                shape: BlockShape::Cube,
                is_solid: false,
                is_transparent: true,
                is_breakable: false,
                top_color: [0.0, 0.0, 0.0, 0.0],
                side_color: [0.0, 0.0, 0.0, 0.0],
                bottom_color: [0.0, 0.0, 0.0, 0.0],
                top_tile: textures::TILE_GENERIC,
                side_tile: textures::TILE_GENERIC,
                bottom_tile: textures::TILE_GENERIC,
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
        def.shape == BlockShape::Cube && def.is_solid && !def.is_transparent
    }

    /// Returns the opaque sRGB RGBA8 color representing this block on top-down maps.
    #[inline]
    pub fn map_color_rgba8(&self, id: BlockId) -> [u8; 4] {
        let def = self.get(id);
        let mut rgba = Color::LinearRgba(LinearRgba::from_f32_array(def.top_color))
            .to_srgba()
            .to_u8_array();
        rgba[3] = 255;
        rgba
    }

    /// Number of slots currently allocated in the registry.
    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    /// Iterates over all registered non-air materials in registration order.
    ///
    /// Any block added via [`BlockRegistry::register`] automatically appears here
    /// and in the in-game Material Catalog.
    pub fn all_materials(&self) -> impl Iterator<Item = &BlockDefinition> {
        self.defs.iter().filter(|def| def.id != BlockId::AIR)
    }

    fn register_defaults(&mut self) {
        self.register(BlockDefinition {
            id: BlockId::AIR,
            name: "Air",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: false,
            is_transparent: true,
            is_breakable: false,
            top_color: [0.0, 0.0, 0.0, 0.0],
            side_color: [0.0, 0.0, 0.0, 0.0],
            bottom_color: [0.0, 0.0, 0.0, 0.0],
            top_tile: textures::TILE_GENERIC,
            side_tile: textures::TILE_GENERIC,
            bottom_tile: textures::TILE_GENERIC,
        });

        self.register(BlockDefinition {
            id: BlockId::GRASS,
            name: "Grass",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.36, 0.68, 0.25, 1.0),
            side_color: srgb_rgba(0.45, 0.42, 0.24, 1.0),
            bottom_color: srgb_rgba(0.46, 0.31, 0.19, 1.0),
            top_tile: textures::TILE_GRASS_TOP,
            side_tile: textures::TILE_GRASS_SIDE,
            bottom_tile: textures::TILE_DIRT,
        });

        self.register(BlockDefinition {
            id: BlockId::DIRT,
            name: "Dirt",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.48, 0.32, 0.20, 1.0),
            side_color: srgb_rgba(0.45, 0.30, 0.18, 1.0),
            bottom_color: srgb_rgba(0.40, 0.26, 0.16, 1.0),
            top_tile: textures::TILE_DIRT,
            side_tile: textures::TILE_DIRT,
            bottom_tile: textures::TILE_DIRT,
        });

        self.register(BlockDefinition {
            id: BlockId::STONE,
            name: "Stone",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.55, 0.56, 0.58, 1.0),
            side_color: srgb_rgba(0.50, 0.51, 0.53, 1.0),
            bottom_color: srgb_rgba(0.45, 0.46, 0.48, 1.0),
            top_tile: textures::TILE_STONE,
            side_tile: textures::TILE_STONE,
            bottom_tile: textures::TILE_STONE,
        });

        self.register(BlockDefinition {
            id: BlockId::SAND,
            name: "Sand",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.86, 0.80, 0.55, 1.0),
            side_color: srgb_rgba(0.82, 0.76, 0.51, 1.0),
            bottom_color: srgb_rgba(0.76, 0.70, 0.47, 1.0),
            top_tile: textures::TILE_SAND,
            side_tile: textures::TILE_SAND,
            bottom_tile: textures::TILE_SAND,
        });

        self.register(BlockDefinition {
            id: BlockId::WATER,
            name: "Water",
            category: BlockCategory::LiquidsAndIce,
            shape: BlockShape::Cube,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.18, 0.46, 0.82, 0.78),
            side_color: srgb_rgba(0.16, 0.42, 0.78, 0.78),
            bottom_color: srgb_rgba(0.12, 0.34, 0.68, 0.78),
            top_tile: textures::TILE_WATER,
            side_tile: textures::TILE_WATER,
            bottom_tile: textures::TILE_WATER,
        });

        self.register(BlockDefinition {
            id: BlockId::WOOD,
            name: "Wood",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.62, 0.48, 0.30, 1.0),
            side_color: srgb_rgba(0.40, 0.27, 0.15, 1.0),
            bottom_color: srgb_rgba(0.55, 0.42, 0.26, 1.0),
            top_tile: textures::TILE_WOOD_TOP,
            side_tile: textures::TILE_WOOD_SIDE,
            bottom_tile: textures::TILE_WOOD_TOP,
        });

        self.register(BlockDefinition {
            id: BlockId::LEAVES,
            name: "Leaves",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.22, 0.52, 0.20, 1.0),
            side_color: srgb_rgba(0.19, 0.47, 0.18, 1.0),
            bottom_color: srgb_rgba(0.16, 0.40, 0.15, 1.0),
            top_tile: textures::TILE_LEAVES,
            side_tile: textures::TILE_LEAVES,
            bottom_tile: textures::TILE_LEAVES,
        });

        self.register(BlockDefinition {
            id: BlockId::BEDROCK,
            name: "Bedrock",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: false,
            top_color: srgb_rgba(0.22, 0.22, 0.24, 1.0),
            side_color: srgb_rgba(0.18, 0.18, 0.20, 1.0),
            bottom_color: srgb_rgba(0.14, 0.14, 0.16, 1.0),
            top_tile: textures::TILE_BEDROCK,
            side_tile: textures::TILE_BEDROCK,
            bottom_tile: textures::TILE_BEDROCK,
        });

        self.register(BlockDefinition {
            id: BlockId::SNOW,
            name: "Snow",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.94, 0.96, 0.99, 1.0),
            side_color: srgb_rgba(0.86, 0.90, 0.96, 1.0),
            bottom_color: srgb_rgba(0.78, 0.83, 0.91, 1.0),
            top_tile: textures::TILE_SNOW,
            side_tile: textures::TILE_SNOW,
            bottom_tile: textures::TILE_SNOW,
        });

        self.register(BlockDefinition {
            id: BlockId::ICE,
            name: "Ice",
            category: BlockCategory::LiquidsAndIce,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.64, 0.85, 0.96, 0.90),
            side_color: srgb_rgba(0.58, 0.80, 0.93, 0.90),
            bottom_color: srgb_rgba(0.50, 0.73, 0.88, 0.90),
            top_tile: textures::TILE_ICE,
            side_tile: textures::TILE_ICE,
            bottom_tile: textures::TILE_ICE,
        });

        self.register(BlockDefinition {
            id: BlockId::SANDSTONE,
            name: "Sandstone",
            category: BlockCategory::Building,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.82, 0.72, 0.48, 1.0),
            side_color: srgb_rgba(0.74, 0.63, 0.40, 1.0),
            bottom_color: srgb_rgba(0.67, 0.56, 0.35, 1.0),
            top_tile: textures::TILE_SANDSTONE_TOP,
            side_tile: textures::TILE_SANDSTONE_SIDE,
            bottom_tile: textures::TILE_SANDSTONE_TOP,
        });

        self.register(BlockDefinition {
            id: BlockId::CACTUS,
            name: "Cactus",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.22, 0.56, 0.24, 1.0),
            side_color: srgb_rgba(0.18, 0.49, 0.20, 1.0),
            bottom_color: srgb_rgba(0.16, 0.43, 0.18, 1.0),
            top_tile: textures::TILE_CACTUS_TOP,
            side_tile: textures::TILE_CACTUS_SIDE,
            bottom_tile: textures::TILE_CACTUS_TOP,
        });

        self.register(BlockDefinition {
            id: BlockId::SPRUCE_WOOD,
            name: "Spruce Wood",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.46, 0.34, 0.22, 1.0),
            side_color: srgb_rgba(0.32, 0.22, 0.14, 1.0),
            bottom_color: srgb_rgba(0.40, 0.29, 0.19, 1.0),
            top_tile: textures::TILE_SPRUCE_WOOD_TOP,
            side_tile: textures::TILE_SPRUCE_WOOD_SIDE,
            bottom_tile: textures::TILE_SPRUCE_WOOD_TOP,
        });

        self.register(BlockDefinition {
            id: BlockId::SPRUCE_LEAVES,
            name: "Spruce Leaves",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.14, 0.34, 0.22, 1.0),
            side_color: srgb_rgba(0.12, 0.30, 0.19, 1.0),
            bottom_color: srgb_rgba(0.10, 0.25, 0.16, 1.0),
            top_tile: textures::TILE_SPRUCE_LEAVES,
            side_tile: textures::TILE_SPRUCE_LEAVES,
            bottom_tile: textures::TILE_SPRUCE_LEAVES,
        });

        self.register(BlockDefinition {
            id: BlockId::MOSS_STONE,
            name: "Moss Stone",
            category: BlockCategory::Building,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.36, 0.48, 0.34, 1.0),
            side_color: srgb_rgba(0.42, 0.47, 0.41, 1.0),
            bottom_color: srgb_rgba(0.37, 0.40, 0.36, 1.0),
            top_tile: textures::TILE_MOSS_STONE,
            side_tile: textures::TILE_MOSS_STONE,
            bottom_tile: textures::TILE_MOSS_STONE,
        });

        self.register(BlockDefinition {
            id: BlockId::RUIN_BRICK,
            name: "Ruin Brick",
            category: BlockCategory::Building,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.64, 0.62, 0.58, 1.0),
            side_color: srgb_rgba(0.56, 0.54, 0.50, 1.0),
            bottom_color: srgb_rgba(0.48, 0.46, 0.43, 1.0),
            top_tile: textures::TILE_RUIN_BRICK,
            side_tile: textures::TILE_RUIN_BRICK,
            bottom_tile: textures::TILE_RUIN_BRICK,
        });

        self.register(BlockDefinition {
            id: BlockId::GOLD_ORE,
            name: "Gold Ore",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.86, 0.72, 0.24, 1.0),
            side_color: srgb_rgba(0.76, 0.63, 0.22, 1.0),
            bottom_color: srgb_rgba(0.66, 0.55, 0.20, 1.0),
            top_tile: textures::TILE_GOLD_ORE,
            side_tile: textures::TILE_GOLD_ORE,
            bottom_tile: textures::TILE_GOLD_ORE,
        });

        self.register(BlockDefinition {
            id: BlockId::CRYSTAL,
            name: "Crystal",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.26, 0.94, 0.98, 1.0),
            side_color: srgb_rgba(0.20, 0.84, 0.92, 1.0),
            bottom_color: srgb_rgba(0.16, 0.72, 0.82, 1.0),
            top_tile: textures::TILE_CRYSTAL,
            side_tile: textures::TILE_CRYSTAL,
            bottom_tile: textures::TILE_CRYSTAL,
        });

        self.register(BlockDefinition {
            id: BlockId::CLAY,
            name: "Clay",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.38, 0.40, 0.34, 1.0),
            side_color: srgb_rgba(0.35, 0.36, 0.31, 1.0),
            bottom_color: srgb_rgba(0.31, 0.32, 0.27, 1.0),
            top_tile: textures::TILE_CLAY,
            side_tile: textures::TILE_CLAY,
            bottom_tile: textures::TILE_CLAY,
        });

        self.register(BlockDefinition {
            id: BlockId::BEACON_CORE,
            name: "Beacon Core",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(1.0, 0.80, 0.22, 1.0),
            side_color: srgb_rgba(0.95, 0.70, 0.16, 1.0),
            bottom_color: srgb_rgba(0.84, 0.58, 0.12, 1.0),
            top_tile: textures::TILE_BEACON_CORE,
            side_tile: textures::TILE_BEACON_CORE,
            bottom_tile: textures::TILE_BEACON_CORE,
        });

        // --- Real-World Trees, Flora, Geology, Ores, Ocean & Human-Made Blocks ---
        self.register(BlockDefinition {
            id: BlockId::BIRCH_WOOD,
            name: "Birch Wood",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.82, 0.74, 0.56, 1.0),
            side_color: srgb_rgba(0.90, 0.89, 0.86, 1.0),
            bottom_color: srgb_rgba(0.76, 0.68, 0.50, 1.0),
            top_tile: textures::TILE_BIRCH_WOOD_TOP,
            side_tile: textures::TILE_BIRCH_WOOD_SIDE,
            bottom_tile: textures::TILE_BIRCH_WOOD_TOP,
        });

        self.register(BlockDefinition {
            id: BlockId::BIRCH_LEAVES,
            name: "Birch Leaves",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.42, 0.68, 0.28, 1.0),
            side_color: srgb_rgba(0.38, 0.62, 0.25, 1.0),
            bottom_color: srgb_rgba(0.32, 0.54, 0.22, 1.0),
            top_tile: textures::TILE_BIRCH_LEAVES,
            side_tile: textures::TILE_BIRCH_LEAVES,
            bottom_tile: textures::TILE_BIRCH_LEAVES,
        });

        self.register(BlockDefinition {
            id: BlockId::PALM_WOOD,
            name: "Palm Wood",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.64, 0.50, 0.32, 1.0),
            side_color: srgb_rgba(0.56, 0.42, 0.26, 1.0),
            bottom_color: srgb_rgba(0.50, 0.38, 0.23, 1.0),
            top_tile: textures::TILE_PALM_WOOD_TOP,
            side_tile: textures::TILE_PALM_WOOD_SIDE,
            bottom_tile: textures::TILE_PALM_WOOD_TOP,
        });

        self.register(BlockDefinition {
            id: BlockId::PALM_LEAVES,
            name: "Palm Leaves",
            category: BlockCategory::Nature,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.24, 0.62, 0.22, 1.0),
            side_color: srgb_rgba(0.20, 0.55, 0.20, 1.0),
            bottom_color: srgb_rgba(0.16, 0.46, 0.16, 1.0),
            top_tile: textures::TILE_PALM_LEAVES,
            side_tile: textures::TILE_PALM_LEAVES,
            bottom_tile: textures::TILE_PALM_LEAVES,
        });

        self.register(BlockDefinition {
            id: BlockId::GRAVEL,
            name: "Gravel",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.54, 0.52, 0.50, 1.0),
            side_color: srgb_rgba(0.50, 0.48, 0.46, 1.0),
            bottom_color: srgb_rgba(0.45, 0.43, 0.41, 1.0),
            top_tile: textures::TILE_GRAVEL,
            side_tile: textures::TILE_GRAVEL,
            bottom_tile: textures::TILE_GRAVEL,
        });

        self.register(BlockDefinition {
            id: BlockId::RED_SAND,
            name: "Red Sand",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.80, 0.44, 0.24, 1.0),
            side_color: srgb_rgba(0.74, 0.40, 0.21, 1.0),
            bottom_color: srgb_rgba(0.68, 0.36, 0.19, 1.0),
            top_tile: textures::TILE_RED_SAND,
            side_tile: textures::TILE_RED_SAND,
            bottom_tile: textures::TILE_RED_SAND,
        });

        self.register(BlockDefinition {
            id: BlockId::GRANITE,
            name: "Granite",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.64, 0.46, 0.40, 1.0),
            side_color: srgb_rgba(0.58, 0.42, 0.36, 1.0),
            bottom_color: srgb_rgba(0.52, 0.37, 0.32, 1.0),
            top_tile: textures::TILE_GRANITE,
            side_tile: textures::TILE_GRANITE,
            bottom_tile: textures::TILE_GRANITE,
        });

        self.register(BlockDefinition {
            id: BlockId::DEEPSLATE,
            name: "Deepslate",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.26, 0.28, 0.32, 1.0),
            side_color: srgb_rgba(0.24, 0.26, 0.30, 1.0),
            bottom_color: srgb_rgba(0.20, 0.22, 0.26, 1.0),
            top_tile: textures::TILE_DEEPSLATE,
            side_tile: textures::TILE_DEEPSLATE,
            bottom_tile: textures::TILE_DEEPSLATE,
        });

        self.register(BlockDefinition {
            id: BlockId::BASALT,
            name: "Basalt",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.22, 0.23, 0.26, 1.0),
            side_color: srgb_rgba(0.20, 0.21, 0.24, 1.0),
            bottom_color: srgb_rgba(0.17, 0.18, 0.21, 1.0),
            top_tile: textures::TILE_BASALT,
            side_tile: textures::TILE_BASALT,
            bottom_tile: textures::TILE_BASALT,
        });

        self.register(BlockDefinition {
            id: BlockId::DRIPSTONE,
            name: "Dripstone",
            category: BlockCategory::Terrain,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.60, 0.50, 0.40, 1.0),
            side_color: srgb_rgba(0.56, 0.46, 0.37, 1.0),
            bottom_color: srgb_rgba(0.50, 0.41, 0.33, 1.0),
            top_tile: textures::TILE_DRIPSTONE,
            side_tile: textures::TILE_DRIPSTONE,
            bottom_tile: textures::TILE_DRIPSTONE,
        });

        self.register(BlockDefinition {
            id: BlockId::COAL_ORE,
            name: "Coal Ore",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.32, 0.33, 0.36, 1.0),
            side_color: srgb_rgba(0.30, 0.31, 0.34, 1.0),
            bottom_color: srgb_rgba(0.26, 0.27, 0.30, 1.0),
            top_tile: textures::TILE_COAL_ORE,
            side_tile: textures::TILE_COAL_ORE,
            bottom_tile: textures::TILE_COAL_ORE,
        });

        self.register(BlockDefinition {
            id: BlockId::IRON_ORE,
            name: "Iron Ore",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.68, 0.58, 0.50, 1.0),
            side_color: srgb_rgba(0.62, 0.53, 0.46, 1.0),
            bottom_color: srgb_rgba(0.56, 0.48, 0.42, 1.0),
            top_tile: textures::TILE_IRON_ORE,
            side_tile: textures::TILE_IRON_ORE,
            bottom_tile: textures::TILE_IRON_ORE,
        });

        self.register(BlockDefinition {
            id: BlockId::COPPER_ORE,
            name: "Copper Ore",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.76, 0.48, 0.34, 1.0),
            side_color: srgb_rgba(0.70, 0.44, 0.31, 1.0),
            bottom_color: srgb_rgba(0.62, 0.40, 0.28, 1.0),
            top_tile: textures::TILE_COPPER_ORE,
            side_tile: textures::TILE_COPPER_ORE,
            bottom_tile: textures::TILE_COPPER_ORE,
        });

        self.register(BlockDefinition {
            id: BlockId::DIAMOND_ORE,
            name: "Diamond Ore",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.32, 0.86, 0.94, 1.0),
            side_color: srgb_rgba(0.28, 0.78, 0.88, 1.0),
            bottom_color: srgb_rgba(0.24, 0.68, 0.78, 1.0),
            top_tile: textures::TILE_DIAMOND_ORE,
            side_tile: textures::TILE_DIAMOND_ORE,
            bottom_tile: textures::TILE_DIAMOND_ORE,
        });

        self.register(BlockDefinition {
            id: BlockId::EMERALD_ORE,
            name: "Emerald Ore",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.24, 0.84, 0.44, 1.0),
            side_color: srgb_rgba(0.20, 0.76, 0.38, 1.0),
            bottom_color: srgb_rgba(0.16, 0.66, 0.34, 1.0),
            top_tile: textures::TILE_EMERALD_ORE,
            side_tile: textures::TILE_EMERALD_ORE,
            bottom_tile: textures::TILE_EMERALD_ORE,
        });

        self.register(BlockDefinition {
            id: BlockId::FOSSIL_STONE,
            name: "Fossil Stone",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.78, 0.76, 0.70, 1.0),
            side_color: srgb_rgba(0.72, 0.70, 0.64, 1.0),
            bottom_color: srgb_rgba(0.64, 0.62, 0.58, 1.0),
            top_tile: textures::TILE_FOSSIL_STONE,
            side_tile: textures::TILE_FOSSIL_STONE,
            bottom_tile: textures::TILE_FOSSIL_STONE,
        });

        self.register(BlockDefinition {
            id: BlockId::LAVA,
            name: "Lava",
            category: BlockCategory::LiquidsAndIce,
            shape: BlockShape::Cube,
            is_solid: false,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.98, 0.48, 0.12, 1.0),
            side_color: srgb_rgba(0.92, 0.40, 0.10, 1.0),
            bottom_color: srgb_rgba(0.84, 0.32, 0.08, 1.0),
            top_tile: textures::TILE_LAVA,
            side_tile: textures::TILE_LAVA,
            bottom_tile: textures::TILE_LAVA,
        });

        self.register(BlockDefinition {
            id: BlockId::CORAL_PINK,
            name: "Pink Coral",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.94, 0.46, 0.68, 1.0),
            side_color: srgb_rgba(0.86, 0.40, 0.62, 1.0),
            bottom_color: srgb_rgba(0.74, 0.34, 0.54, 1.0),
            top_tile: textures::TILE_CORAL_PINK,
            side_tile: textures::TILE_CORAL_PINK,
            bottom_tile: textures::TILE_CORAL_PINK,
        });

        self.register(BlockDefinition {
            id: BlockId::CORAL_BLUE,
            name: "Blue Coral",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.28, 0.58, 0.96, 1.0),
            side_color: srgb_rgba(0.24, 0.52, 0.88, 1.0),
            bottom_color: srgb_rgba(0.20, 0.44, 0.78, 1.0),
            top_tile: textures::TILE_CORAL_BLUE,
            side_tile: textures::TILE_CORAL_BLUE,
            bottom_tile: textures::TILE_CORAL_BLUE,
        });

        self.register(BlockDefinition {
            id: BlockId::KELP,
            name: "Sea Kelp",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.18, 0.58, 0.34, 1.0),
            side_color: srgb_rgba(0.16, 0.52, 0.30, 1.0),
            bottom_color: srgb_rgba(0.12, 0.44, 0.26, 1.0),
            top_tile: textures::TILE_KELP,
            side_tile: textures::TILE_KELP,
            bottom_tile: textures::TILE_KELP,
        });

        self.register(BlockDefinition {
            id: BlockId::PACKED_ICE,
            name: "Packed Ice",
            category: BlockCategory::LiquidsAndIce,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.58, 0.80, 0.96, 1.0),
            side_color: srgb_rgba(0.52, 0.74, 0.92, 1.0),
            bottom_color: srgb_rgba(0.46, 0.68, 0.86, 1.0),
            top_tile: textures::TILE_PACKED_ICE,
            side_tile: textures::TILE_PACKED_ICE,
            bottom_tile: textures::TILE_PACKED_ICE,
        });

        self.register(BlockDefinition {
            id: BlockId::RED_FLOWER,
            name: "Wild Poppy",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.88, 0.22, 0.24, 1.0),
            side_color: srgb_rgba(0.82, 0.20, 0.22, 1.0),
            bottom_color: srgb_rgba(0.32, 0.58, 0.24, 1.0),
            top_tile: textures::TILE_RED_FLOWER,
            side_tile: textures::TILE_RED_FLOWER,
            bottom_tile: textures::TILE_RED_FLOWER,
        });

        self.register(BlockDefinition {
            id: BlockId::YELLOW_FLOWER,
            name: "Dandelion",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.96, 0.84, 0.22, 1.0),
            side_color: srgb_rgba(0.90, 0.78, 0.20, 1.0),
            bottom_color: srgb_rgba(0.32, 0.58, 0.24, 1.0),
            top_tile: textures::TILE_YELLOW_FLOWER,
            side_tile: textures::TILE_YELLOW_FLOWER,
            bottom_tile: textures::TILE_YELLOW_FLOWER,
        });

        self.register(BlockDefinition {
            id: BlockId::TALL_GRASS,
            name: "Tall Grass",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.36, 0.70, 0.26, 1.0),
            side_color: srgb_rgba(0.32, 0.64, 0.24, 1.0),
            bottom_color: srgb_rgba(0.26, 0.54, 0.20, 1.0),
            top_tile: textures::TILE_TALL_GRASS,
            side_tile: textures::TILE_TALL_GRASS,
            bottom_tile: textures::TILE_TALL_GRASS,
        });

        self.register(BlockDefinition {
            id: BlockId::MUSHROOM,
            name: "Mushroom",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.82, 0.22, 0.20, 1.0),
            side_color: srgb_rgba(0.84, 0.78, 0.70, 1.0),
            bottom_color: srgb_rgba(0.76, 0.70, 0.62, 1.0),
            top_tile: textures::TILE_MUSHROOM,
            side_tile: textures::TILE_MUSHROOM,
            bottom_tile: textures::TILE_MUSHROOM,
        });

        self.register(BlockDefinition {
            id: BlockId::REEDS,
            name: "River Reeds",
            category: BlockCategory::Nature,
            shape: BlockShape::CrossPlant,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.36, 0.62, 0.26, 1.0),
            side_color: srgb_rgba(0.34, 0.58, 0.24, 1.0),
            bottom_color: srgb_rgba(0.28, 0.50, 0.20, 1.0),
            top_tile: textures::TILE_REEDS,
            side_tile: textures::TILE_REEDS,
            bottom_tile: textures::TILE_REEDS,
        });

        self.register(BlockDefinition {
            id: BlockId::LILY_PAD,
            name: "Lily Pad",
            category: BlockCategory::Nature,
            shape: BlockShape::FlatLayer,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.20, 0.54, 0.22, 1.0),
            side_color: srgb_rgba(0.18, 0.48, 0.20, 1.0),
            bottom_color: srgb_rgba(0.14, 0.40, 0.16, 1.0),
            top_tile: textures::TILE_LILY_PAD,
            side_tile: textures::TILE_LILY_PAD,
            bottom_tile: textures::TILE_LILY_PAD,
        });

        self.register(BlockDefinition {
            id: BlockId::PLANKS,
            name: "Timber Planks",
            category: BlockCategory::Building,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.68, 0.50, 0.32, 1.0),
            side_color: srgb_rgba(0.64, 0.46, 0.29, 1.0),
            bottom_color: srgb_rgba(0.58, 0.42, 0.26, 1.0),
            top_tile: textures::TILE_PLANKS,
            side_tile: textures::TILE_PLANKS,
            bottom_tile: textures::TILE_PLANKS,
        });

        self.register(BlockDefinition {
            id: BlockId::RAIL_TRACK,
            name: "Mine Rail",
            category: BlockCategory::Building,
            shape: BlockShape::FlatLayer,
            is_solid: false,
            is_transparent: true,
            is_breakable: true,
            top_color: srgb_rgba(0.72, 0.74, 0.78, 1.0),
            side_color: srgb_rgba(0.56, 0.42, 0.28, 1.0),
            bottom_color: srgb_rgba(0.48, 0.36, 0.24, 1.0),
            top_tile: textures::TILE_RAIL_TRACK,
            side_tile: textures::TILE_RAIL_TRACK,
            bottom_tile: textures::TILE_RAIL_TRACK,
        });

        self.register(BlockDefinition {
            id: BlockId::LANTERN,
            name: "Lantern",
            category: BlockCategory::Building,
            shape: BlockShape::Lantern,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.98, 0.84, 0.42, 1.0),
            side_color: srgb_rgba(0.96, 0.76, 0.32, 1.0),
            bottom_color: srgb_rgba(0.84, 0.64, 0.26, 1.0),
            top_tile: textures::TILE_LANTERN,
            side_tile: textures::TILE_LANTERN,
            bottom_tile: textures::TILE_LANTERN,
        });
    }
}

/// Converts perceptual sRGB values to linear RGBA for vertex color attributes.
#[inline]
pub fn srgb_rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    Color::srgba(r, g, b, a).to_linear().to_f32_array()
}

fn setup_block_texture_atlas(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let atlas = BlockTextureAtlas::generate(&mut images);
    commands.insert_resource(atlas);
}

/// Plugin that initializes the global [`BlockRegistry`], [`PlayerHotbar`], and [`BlockTextureAtlas`].
pub struct BlocksPlugin;

impl Plugin for BlocksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockRegistry>()
            .init_resource::<PlayerHotbar>()
            .add_systems(PreStartup, setup_block_texture_atlas);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newly_registered_material_appears_in_all_materials_under_category() {
        let mut registry = BlockRegistry::default();
        let before = registry.all_materials().count();

        let custom_id = BlockId(99);
        registry.register(BlockDefinition {
            id: custom_id,
            name: "Obsidian",
            category: BlockCategory::Treasures,
            shape: BlockShape::Cube,
            is_solid: true,
            is_transparent: false,
            is_breakable: true,
            top_color: srgb_rgba(0.12, 0.08, 0.18, 1.0),
            side_color: srgb_rgba(0.10, 0.07, 0.15, 1.0),
            bottom_color: srgb_rgba(0.08, 0.05, 0.12, 1.0),
            top_tile: textures::TILE_GENERIC,
            side_tile: textures::TILE_GENERIC,
            bottom_tile: textures::TILE_GENERIC,
        });

        assert_eq!(registry.all_materials().count(), before + 1);
        let found = registry
            .all_materials()
            .find(|def| def.id == custom_id)
            .expect("custom registered block must appear in all_materials()");
        assert_eq!(found.name, "Obsidian");
        assert_eq!(found.category, BlockCategory::Treasures);
    }

    #[test]
    fn hotbar_equip_or_select_reuses_existing_slot_or_replaces_active() {
        let mut hotbar = PlayerHotbar::default();
        assert_eq!(hotbar.equip_or_select(0, BlockId::STONE), 2);
        assert_eq!(hotbar.equip_or_select(3, BlockId::SNOW), 3);
        assert_eq!(hotbar.get(3), BlockId::SNOW);
    }
}
