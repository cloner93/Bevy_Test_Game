//! Block identifiers, metadata definitions, and the global block registry.
//!
//! Keeping block properties in a data-driven [`BlockRegistry`] resource decouples
//! gameplay rules, meshing, and terrain generation from hard-coded enums.

mod defaults;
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

/// Plugin that initializes the global [`BlockRegistry`] and [`BlockTextureAtlas`].
pub struct BlocksPlugin;

impl Plugin for BlocksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockRegistry>()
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
}
