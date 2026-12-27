//! Procedural 16x16 pixel-art texture atlas and animated 3D schematic block renderer.
//!
//! Generates crisp nearest-neighbor voxel textures at startup with zero external asset
//! files, and provides a fast software 3D cube rasterizer for the Material Catalog's
//! animated schematic preview and isometric row icons.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::blocks::{BlockDefinition, BlockId};

/// Pixels per side of each square block face texture tile.
pub const TILE_SIZE: usize = 16;
/// Number of tile columns in the texture atlas (`8 * 16 = 128` px wide).
pub const ATLAS_COLS: usize = 8;
/// Number of tile rows in the texture atlas (`8 * 16 = 128` px tall, 64 tile slots).
pub const ATLAS_ROWS: usize = 8;
pub const ATLAS_WIDTH: usize = ATLAS_COLS * TILE_SIZE;
pub const ATLAS_HEIGHT: usize = ATLAS_ROWS * TILE_SIZE;

// Dedicated atlas tile indices. Tile 0 is a neutral grayscale grain fallback for future custom blocks.
pub const TILE_GENERIC: u16 = 0;
pub const TILE_GRASS_TOP: u16 = 1;
pub const TILE_GRASS_SIDE: u16 = 2;
pub const TILE_DIRT: u16 = 3;
pub const TILE_STONE: u16 = 4;
pub const TILE_SAND: u16 = 5;
pub const TILE_WATER: u16 = 6;
pub const TILE_WOOD_TOP: u16 = 7;
pub const TILE_WOOD_SIDE: u16 = 8;
pub const TILE_LEAVES: u16 = 9;
pub const TILE_BEDROCK: u16 = 10;
pub const TILE_SNOW: u16 = 11;
pub const TILE_ICE: u16 = 12;
pub const TILE_SANDSTONE_TOP: u16 = 13;
pub const TILE_SANDSTONE_SIDE: u16 = 14;
pub const TILE_CACTUS_TOP: u16 = 15;
pub const TILE_CACTUS_SIDE: u16 = 16;
pub const TILE_SPRUCE_WOOD_TOP: u16 = 17;
pub const TILE_SPRUCE_WOOD_SIDE: u16 = 18;
pub const TILE_SPRUCE_LEAVES: u16 = 19;
pub const TILE_MOSS_STONE: u16 = 20;
pub const TILE_RUIN_BRICK: u16 = 21;
pub const TILE_GOLD_ORE: u16 = 22;
pub const TILE_CRYSTAL: u16 = 23;
pub const TILE_CLAY: u16 = 24;
pub const TILE_BEACON_CORE: u16 = 25;
pub const TILE_BIRCH_WOOD_TOP: u16 = 26;
pub const TILE_BIRCH_WOOD_SIDE: u16 = 27;
pub const TILE_BIRCH_LEAVES: u16 = 28;
pub const TILE_PALM_WOOD_TOP: u16 = 29;
pub const TILE_PALM_WOOD_SIDE: u16 = 30;
pub const TILE_PALM_LEAVES: u16 = 31;
pub const TILE_GRAVEL: u16 = 32;
pub const TILE_RED_SAND: u16 = 33;
pub const TILE_GRANITE: u16 = 34;
pub const TILE_DEEPSLATE: u16 = 35;
pub const TILE_BASALT: u16 = 36;
pub const TILE_DRIPSTONE: u16 = 37;
pub const TILE_COAL_ORE: u16 = 38;
pub const TILE_IRON_ORE: u16 = 39;
pub const TILE_COPPER_ORE: u16 = 40;
pub const TILE_DIAMOND_ORE: u16 = 41;
pub const TILE_EMERALD_ORE: u16 = 42;
pub const TILE_FOSSIL_STONE: u16 = 43;
pub const TILE_LAVA: u16 = 44;
pub const TILE_CORAL_PINK: u16 = 45;
pub const TILE_CORAL_BLUE: u16 = 46;
pub const TILE_KELP: u16 = 47;
pub const TILE_PACKED_ICE: u16 = 48;
pub const TILE_RED_FLOWER: u16 = 49;
pub const TILE_YELLOW_FLOWER: u16 = 50;
pub const TILE_TALL_GRASS: u16 = 51;
pub const TILE_MUSHROOM: u16 = 52;
pub const TILE_REEDS: u16 = 53;
pub const TILE_LILY_PAD: u16 = 54;
pub const TILE_PLANKS: u16 = 55;
pub const TILE_RAIL_TRACK: u16 = 56;
pub const TILE_LANTERN: u16 = 57;

/// Shared procedural texture atlas used by both 3D chunk meshes and UI material previews.
#[derive(Resource, Clone)]
pub struct BlockTextureAtlas {
    pub atlas_handle: Handle<Image>,
    /// Raw sRGB RGBA8 pixel buffer (`ATLAS_WIDTH * ATLAS_HEIGHT * 4`).
    pub pixels: Vec<u8>,
}

impl BlockTextureAtlas {
    /// Generates the complete procedural pixel-art atlas and registers it in `Assets<Image>`.
    pub fn generate(images: &mut Assets<Image>) -> Self {
        let pixels = build_atlas_pixels();
        let mut image = Image::new(
            Extent3d {
                width: ATLAS_WIDTH as u32,
                height: ATLAS_HEIGHT as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::nearest();
        let atlas_handle = images.add(image);
        Self {
            atlas_handle,
            pixels,
        }
    }

    /// Returns the UV rectangle `(uv_min, uv_max)` for `tile_idx` with a small bleeding guard.
    #[inline]
    pub fn tile_uv_rect(tile_idx: u16) -> ([f32; 2], [f32; 2]) {
        let idx = (tile_idx as usize).min(ATLAS_COLS * ATLAS_ROWS - 1);
        let col = idx % ATLAS_COLS;
        let row = idx / ATLAS_COLS;
        let du = 1.0 / ATLAS_COLS as f32;
        let dv = 1.0 / ATLAS_ROWS as f32;
        let inset_u = du * 0.002;
        let inset_v = dv * 0.002;
        let u0 = col as f32 * du + inset_u;
        let v0 = row as f32 * dv + inset_v;
        let u1 = (col + 1) as f32 * du - inset_u;
        let v1 = (row + 1) as f32 * dv - inset_v;
        ([u0, v0], [u1, v1])
    }

    /// Samples a single sRGB RGBA8 pixel `(tx, ty)` inside `tile_idx`.
    #[inline]
    pub fn sample_tile_pixel(&self, tile_idx: u16, tx: usize, ty: usize) -> [u8; 4] {
        let idx = (tile_idx as usize).min(ATLAS_COLS * ATLAS_ROWS - 1);
        let col = idx % ATLAS_COLS;
        let row = idx / ATLAS_COLS;
        let px = col * TILE_SIZE + tx.min(TILE_SIZE - 1);
        let py = row * TILE_SIZE + ty.min(TILE_SIZE - 1);
        let off = (py * ATLAS_WIDTH + px) * 4;
        [
            self.pixels[off],
            self.pixels[off + 1],
            self.pixels[off + 2],
            self.pixels[off + 3],
        ]
    }

    /// Samples a face texel for `def`, applying linear tint automatically if using the fallback tile.
    #[inline]
    pub fn sample_block_face(&self, def: &BlockDefinition, normal: IVec3, u: f32, v: f32) -> [u8; 4] {
        let tile = def.tile_for_normal(normal);
        let tx = ((u.clamp(0.0, 0.9999)) * TILE_SIZE as f32) as usize;
        let ty = ((v.clamp(0.0, 0.9999)) * TILE_SIZE as f32) as usize;
        let raw = self.sample_tile_pixel(tile, tx, ty);
        if tile == TILE_GENERIC {
            let tint = Color::LinearRgba(LinearRgba::from_f32_array(def.color_for_normal(normal)))
                .to_srgba()
                .to_u8_array();
            [
                ((raw[0] as u16 * tint[0] as u16) / 255) as u8,
                ((raw[1] as u16 * tint[1] as u16) / 255) as u8,
                ((raw[2] as u16 * tint[2] as u16) / 255) as u8,
                255,
            ]
        } else {
            raw
        }
    }

    /// Writes a 16x16 orthographic face tile preview into an `RGBA8` buffer (`16 * 16 * 4`).
    pub fn render_orthographic_face(&self, buf: &mut [u8], def: &BlockDefinition, normal: IVec3) {
        for ty in 0..TILE_SIZE {
            for tx in 0..TILE_SIZE {
                let u = (tx as f32 + 0.5) / TILE_SIZE as f32;
                let v = (ty as f32 + 0.5) / TILE_SIZE as f32;
                let c = self.sample_block_face(def, normal, u, v);
                let off = (ty * TILE_SIZE + tx) * 4;
                buf[off..off + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }

    /// Renders a static isometric 3D block icon (`size x size`) for catalog table rows.
    pub fn create_isometric_icon(&self, def: &BlockDefinition, size: usize) -> Image {
        let mut buf = vec![0u8; size * size * 4];
        self.render_rotating_schematic(
            &mut buf,
            size,
            def,
            0.785, // classic 45° isometric yaw
            0.56,  // classic isometric pitch
            0.0,
            0.0,
            false,
        );
        let mut img = Image::new(
            Extent3d {
                width: size as u32,
                height: size as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            buf,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        img.sampler = ImageSampler::nearest();
        img
    }

    /// Renders an animated 3D rotating & bobbing schematic voxel block into `buf` (`size x size`).
    ///
    /// Uses an analytical ray-box intersection against the rotated unit cube so textures stay
    /// razor-sharp at any rotation angle without triangle seam artifacts.
    #[allow(clippy::too_many_arguments)]
    pub fn render_rotating_schematic(
        &self,
        buf: &mut [u8],
        size: usize,
        def: &BlockDefinition,
        yaw: f32,
        pitch: f32,
        bob_offset: f32,
        anim_time: f32,
        draw_backdrop: bool,
    ) {
        let half = size as f32 * 0.5;
        let rot = Quat::from_rotation_x(pitch) * Quat::from_rotation_y(yaw);
        let inv_rot = rot.inverse();

        // Subtle luminous aura for crystal, beacon core, lava & lantern blocks.
        let is_luminous = matches!(
            def.id,
            BlockId::CRYSTAL | BlockId::BEACON_CORE | BlockId::LAVA | BlockId::LANTERN
        );
        let pulse = 0.5 + 0.5 * (anim_time * 3.2).sin();
        let aura_color = if def.id == BlockId::CRYSTAL {
            [40.0, 225.0, 240.0]
        } else if def.id == BlockId::LAVA {
            [255.0, 108.0, 28.0]
        } else {
            [255.0, 196.0, 56.0]
        };

        // Light direction in view space (slightly top-left-front).
        let light_dir = Vec3::new(0.45, 0.78, 0.55).normalize();

        for py in 0..size {
            for px in 0..size {
                let mut rgba = if draw_backdrop {
                    schematic_backdrop_pixel(px, py, size, anim_time)
                } else {
                    [0, 0, 0, 0]
                };

                // Orthographic ray in view space looking along -Z toward origin.
                let vx = (px as f32 + 0.5 - half) / (size as f32 * 0.44);
                let vy = -((py as f32 + 0.5 - half) / (size as f32 * 0.44)) - bob_offset;

                // Soft elliptical shadow beneath the floating cube in schematic backdrop mode.
                if draw_backdrop {
                    let sx = vx / 0.85;
                    let sy = (vy + 0.92 + bob_offset * 0.5) / 0.22;
                    let sd = sx * sx + sy * sy;
                    if sd < 1.0 {
                        let k = 1.0 - (1.0 - sd) * 0.42;
                        rgba[0] = (rgba[0] as f32 * k) as u8;
                        rgba[1] = (rgba[1] as f32 * k) as u8;
                        rgba[2] = (rgba[2] as f32 * k) as u8;
                    }
                    if is_luminous {
                        let glow_d = (vx * vx + vy * vy).sqrt();
                        if glow_d < 1.15 {
                            let g = ((1.15 - glow_d) / 1.15).powi(2) * (0.20 + 0.16 * pulse);
                            rgba[0] = (rgba[0] as f32 + aura_color[0] * g).min(255.0) as u8;
                            rgba[1] = (rgba[1] as f32 + aura_color[1] * g).min(255.0) as u8;
                            rgba[2] = (rgba[2] as f32 + aura_color[2] * g).min(255.0) as u8;
                        }
                    }
                }

                let ray_origin = inv_rot * Vec3::new(vx, vy, 3.0);
                let ray_dir = inv_rot * Vec3::NEG_Z;

                if let Some((hit_pos, normal)) = intersect_unit_cube(ray_origin, ray_dir) {
                    let (u, v) = face_uv(hit_pos, normal);
                    let tex = self.sample_block_face(def, normal, u, v);
                    if tex[3] < 128 {
                        let off = (py * size + px) * 4;
                        buf[off..off + 4].copy_from_slice(&rgba);
                        continue;
                    }

                    // Compute crisp directional face shading in view space.
                    let view_normal = rot * normal.as_vec3();
                    let ndl = view_normal.dot(light_dir).clamp(0.0, 1.0);
                    let face_bias = if normal.y > 0 {
                        1.04
                    } else if normal.y < 0 {
                        0.68
                    } else {
                        0.88
                    };
                    let mut shade = (0.58 + 0.42 * ndl) * face_bias;
                    if is_luminous {
                        shade = (shade + 0.16 + 0.10 * pulse).min(1.22);
                    }

                    // Subtle schematic edge highlight on cube borders.
                    let edge_dist = (u.min(1.0 - u)).min(v.min(1.0 - v));
                    let edge_boost = if draw_backdrop && edge_dist < 0.055 {
                        14.0
                    } else {
                        0.0
                    };

                    rgba = [
                        (tex[0] as f32 * shade + edge_boost).clamp(0.0, 255.0) as u8,
                        (tex[1] as f32 * shade + edge_boost).clamp(0.0, 255.0) as u8,
                        (tex[2] as f32 * shade + edge_boost).clamp(0.0, 255.0) as u8,
                        255,
                    ];
                }

                let off = (py * size + px) * 4;
                buf[off..off + 4].copy_from_slice(&rgba);
            }
        }
    }
}

/// Blueprint-style grid background with subtle animated scanline for the schematic stage.
#[inline]
fn schematic_backdrop_pixel(px: usize, py: usize, size: usize, anim_time: f32) -> [u8; 4] {
    let mut r: i32 = 12;
    let mut g: i32 = 17;
    let mut b: i32 = 27;

    // Subtle schematic grid every 12 pixels.
    if px.is_multiple_of(12) || py.is_multiple_of(12) {
        r += 7;
        g += 11;
        b += 18;
    }

    // Center crosshair axes.
    let mid = size / 2;
    if px == mid || py == mid {
        r += 4;
        g += 8;
        b += 14;
    }

    // Gentle moving horizontal scanline.
    let scan_y = ((anim_time * 18.0) as usize) % size;
    if py == scan_y {
        r += 10;
        g += 20;
        b += 28;
    }

    // Corner blueprint bracket ticks.
    let m = 4;
    let len = 10;
    let near_left = px >= m && px < m + len;
    let near_right = px + m + len >= size && px + m < size;
    let near_top = py >= m && py < m + len;
    let near_bottom = py + m + len >= size && py + m < size;
    let on_corner = ((py == m || py + m + 1 == size) && (near_left || near_right))
        || ((px == m || px + m + 1 == size) && (near_top || near_bottom));
    if on_corner {
        return [86, 152, 214, 255];
    }

    [r.min(255) as u8, g.min(255) as u8, b.min(255) as u8, 255]
}

/// Slab ray intersection against the centered cube `[-0.5, 0.5]^3`.
#[inline]
fn intersect_unit_cube(origin: Vec3, dir: Vec3) -> Option<(Vec3, IVec3)> {
    let mut t_min = f32::NEG_INFINITY;
    let mut t_max = f32::INFINITY;
    let mut hit_normal = IVec3::ZERO;

    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        if d.abs() < 1e-6 {
            if !(-0.5..=0.5).contains(&o) {
                return None;
            }
            continue;
        }
        let inv_d = 1.0 / d;
        let mut t1 = (-0.5 - o) * inv_d;
        let mut t2 = (0.5 - o) * inv_d;
        let mut n_sign = -1;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
            n_sign = 1;
        }
        if t1 > t_min {
            t_min = t1;
            hit_normal = match axis {
                0 => IVec3::new(n_sign, 0, 0),
                1 => IVec3::new(0, n_sign, 0),
                _ => IVec3::new(0, 0, n_sign),
            };
        }
        t_max = t_max.min(t2);
        if t_min > t_max {
            return None;
        }
    }

    if t_max < 0.0 {
        return None;
    }
    let t = if t_min >= 0.0 { t_min } else { t_max };
    Some((origin + dir * t, hit_normal))
}

/// Computes local `[0, 1]` face UVs from a hit point on `[-0.5, 0.5]^3`.
#[inline]
fn face_uv(p: Vec3, normal: IVec3) -> (f32, f32) {
    if normal.y > 0 {
        (p.x + 0.5, p.z + 0.5)
    } else if normal.y < 0 {
        (p.x + 0.5, 0.5 - p.z)
    } else if normal.x > 0 {
        (0.5 - p.z, 0.5 - p.y)
    } else if normal.x < 0 {
        (p.z + 0.5, 0.5 - p.y)
    } else if normal.z > 0 {
        (p.x + 0.5, 0.5 - p.y)
    } else {
        (0.5 - p.x, 0.5 - p.y)
    }
}

/// Generates all 16x16 pixel-art tiles into a single `ATLAS_WIDTH x ATLAS_HEIGHT` RGBA8 buffer.
pub fn build_atlas_pixels() -> Vec<u8> {
    let mut buf = vec![255u8; ATLAS_WIDTH * ATLAS_HEIGHT * 4];

    // Tile 0: neutral high-key speckled grain (for future custom blocks tinted by vertex color).
    fill_tile(&mut buf, TILE_GENERIC, |x, y| {
        let n = hash2(x, y, 0) as i32 % 24 - 12;
        let v = (232 + n).clamp(196, 255) as u8;
        [v, v, v, 255]
    });

    // Tile 1: Grass top — lush dappled meadow blades.
    fill_tile(&mut buf, TILE_GRASS_TOP, |x, y| {
        let h = hash2(x, y, 1);
        let blade = ((x * 3 + y * 5) ^ (h as usize)) % 7;
        let base = match blade {
            0 => [74, 152, 54],
            1 | 2 => [92, 174, 66],
            3 | 4 => [104, 186, 74],
            5 => [122, 198, 86],
            _ => [82, 162, 58],
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 2: Grass side — overhanging lush grass fringe over rich earthy dirt.
    fill_tile(&mut buf, TILE_GRASS_SIDE, |x, y| {
        let h = hash2(x, y, 2);
        let fringe = 3 + (hash2(x, 0, 202) % 3) as usize;
        if y < fringe {
            let base = if y == fringe - 1 {
                [72, 144, 52]
            } else {
                [96, 176, 68]
            };
            jitter_rgb(base, h, 10)
        } else {
            dirt_pixel(x, y, h)
        }
    });

    // Tile 3: Dirt — organic soil with darker clods & tiny pebbles.
    fill_tile(&mut buf, TILE_DIRT, |x, y| {
        let h = hash2(x, y, 3);
        dirt_pixel(x, y, h)
    });

    // Tile 4: Stone — layered rocky grain with subtle horizontal fractures.
    fill_tile(&mut buf, TILE_STONE, |x, y| {
        let h = hash2(x, y, 4);
        stone_pixel(x, y, h)
    });

    // Tile 5: Sand — warm wind-rippled desert grains.
    fill_tile(&mut buf, TILE_SAND, |x, y| {
        let h = hash2(x, y, 5);
        let wave = ((y * 2 + x / 3) % 6) as i32;
        let base = if wave == 0 || wave == 1 {
            [232, 218, 158]
        } else if wave == 4 {
            [208, 192, 130]
        } else {
            [222, 206, 144]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 6: Water — layered translucent ocean ripples with bright crest glints.
    fill_tile(&mut buf, TILE_WATER, |x, y| {
        let h = hash2(x, y, 6);
        let ripple = ((x + (y / 2) * 3) % 8 == 0) || ((x + 4 + y * 2) % 11 == 0);
        let base = if ripple && (y % 4 == 1 || y % 4 == 2) {
            [92, 176, 240]
        } else if (x + y) % 5 == 0 {
            [42, 114, 206]
        } else {
            [52, 134, 224]
        };
        let mut c = jitter_rgb(base, h, 7);
        c[3] = 215;
        c
    });

    // Tile 7: Wood top — concentric oak growth rings & dark bark rim.
    fill_tile(&mut buf, TILE_WOOD_TOP, |x, y| {
        let h = hash2(x, y, 7);
        let dx = (x as i32 - 7).abs().max((y as i32 - 7).abs());
        let base = if dx >= 7 {
            [92, 62, 34]
        } else if dx % 2 == 0 {
            [172, 136, 86]
        } else {
            [144, 110, 66]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 8: Wood side — vertical fibrous oak bark grooves.
    fill_tile(&mut buf, TILE_WOOD_SIDE, |x, y| {
        let h = hash2(x, y, 8);
        let groove = (x % 4 == 0) || (x % 4 == 2 && (y + x) % 5 == 0);
        let base = if groove {
            [82, 54, 30]
        } else if x % 4 == 1 {
            [116, 80, 46]
        } else {
            [102, 68, 38]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 9: Leaves — dappled foliage clusters with sun-lit highlights & deep shadows.
    fill_tile(&mut buf, TILE_LEAVES, |x, y| {
        let h = hash2(x, y, 9);
        let pat = ((x * 7 + y * 13) ^ (h as usize)) % 9;
        let base = match pat {
            0 | 1 => [30, 82, 30],
            2 | 3 => [46, 118, 42],
            4..=6 => [62, 146, 52],
            _ => [84, 174, 66],
        };
        jitter_rgb(base, h, 9)
    });

    // Tile 10: Bedrock — dark jagged high-contrast volcanic fractures.
    fill_tile(&mut buf, TILE_BEDROCK, |x, y| {
        let h = hash2(x, y, 10);
        let v = match h % 6 {
            0 => [26, 26, 30],
            1 | 2 => [48, 48, 54],
            3 | 4 => [70, 72, 78],
            _ => [96, 98, 106],
        };
        jitter_rgb(v, h, 6)
    });

    // Tile 11: Snow — crisp cool white with pale ice-blue sparkle drifts.
    fill_tile(&mut buf, TILE_SNOW, |x, y| {
        let h = hash2(x, y, 11);
        let base = if h.is_multiple_of(11) {
            [255, 255, 255]
        } else if (x + y * 2) % 7 == 0 {
            [222, 234, 248]
        } else {
            [240, 246, 254]
        };
        jitter_rgb(base, h, 5)
    });

    // Tile 12: Ice — translucent cyan crystal with diagonal frost streaks.
    fill_tile(&mut buf, TILE_ICE, |x, y| {
        let h = hash2(x, y, 12);
        let streak = (x + y == 10 || x + y == 11 || x + y == 21) && (x % 3 != 0);
        let border = x == 0 || y == 0 || x == 15 || y == 15;
        let base = if streak {
            [224, 246, 255]
        } else if border {
            [140, 204, 238]
        } else {
            [164, 220, 248]
        };
        let mut c = jitter_rgb(base, h, 6);
        c[3] = 232;
        c
    });

    // Tile 13: Sandstone top — smooth carved desert stone with subtle chiseled border.
    fill_tile(&mut buf, TILE_SANDSTONE_TOP, |x, y| {
        let h = hash2(x, y, 13);
        let border = x == 0 || y == 0 || x == 15 || y == 15;
        let base = if border {
            [190, 166, 108]
        } else {
            [218, 196, 134]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 14: Sandstone side — horizontal sedimentary strata bands.
    fill_tile(&mut buf, TILE_SANDSTONE_SIDE, |x, y| {
        let h = hash2(x, y, 14);
        let base = match y {
            0..=2 => [222, 200, 140],
            3 => [186, 160, 102],
            4..=8 => [212, 188, 126],
            9 | 10 => [194, 168, 110],
            11..=14 => [206, 182, 122],
            _ => [176, 150, 96],
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 15: Cactus top — ribbed radial star pattern.
    fill_tile(&mut buf, TILE_CACTUS_TOP, |x, y| {
        let h = hash2(x, y, 15);
        let d = (x as i32 - 7).abs().max((y as i32 - 7).abs());
        let base = if d <= 2 {
            [92, 166, 84]
        } else if d == 7 {
            [36, 98, 42]
        } else {
            [56, 142, 62]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 16: Cactus side — vertical ridges with tiny pale spines.
    fill_tile(&mut buf, TILE_CACTUS_SIDE, |x, y| {
        let h = hash2(x, y, 16);
        let spine = (x % 4 == 1) && (y % 5 == 2);
        let base = if spine {
            [214, 224, 186]
        } else if x % 4 == 0 {
            [34, 96, 40]
        } else if x % 4 == 2 {
            [68, 158, 72]
        } else {
            [52, 136, 58]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 17: Spruce wood top — dark bark rim with warm pine rings.
    fill_tile(&mut buf, TILE_SPRUCE_WOOD_TOP, |x, y| {
        let h = hash2(x, y, 17);
        let dx = (x as i32 - 7).abs().max((y as i32 - 7).abs());
        let base = if dx >= 7 {
            [62, 42, 26]
        } else if dx % 2 == 0 {
            [132, 98, 64]
        } else {
            [106, 76, 48]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 18: Spruce wood side — deep vertical pine bark.
    fill_tile(&mut buf, TILE_SPRUCE_WOOD_SIDE, |x, y| {
        let h = hash2(x, y, 18);
        let base = if x % 3 == 0 {
            [56, 38, 24]
        } else if x % 3 == 1 {
            [86, 58, 36]
        } else {
            [72, 48, 30]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 19: Spruce leaves — dense dark evergreen needles.
    fill_tile(&mut buf, TILE_SPRUCE_LEAVES, |x, y| {
        let h = hash2(x, y, 19);
        let pat = ((x * 5 + y * 11) ^ (h as usize)) % 7;
        let base = match pat {
            0 | 1 => [22, 56, 36],
            2 | 3 => [34, 82, 52],
            4 | 5 => [46, 102, 66],
            _ => [60, 120, 78],
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 20: Moss stone — weathered cracked stone with creeping vibrant moss.
    fill_tile(&mut buf, TILE_MOSS_STONE, |x, y| {
        let h = hash2(x, y, 20);
        let moss_patch = ((x * 3 + y * 7) % 13 < 5) && !h.is_multiple_of(3);
        if moss_patch {
            jitter_rgb([74, 134, 62], h, 10)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 21: Ruin brick — staggered ancient masonry blocks with dark mortar seams.
    fill_tile(&mut buf, TILE_RUIN_BRICK, |x, y| {
        let h = hash2(x, y, 21);
        let row = y / 4;
        let local_y = y % 4;
        let shifted_x = (x + (row % 2) * 4) % 8;
        let is_mortar = local_y == 0 || shifted_x == 0;
        let is_highlight = local_y == 1 && shifted_x > 0;
        let base = if is_mortar {
            [92, 88, 82]
        } else if is_highlight {
            [176, 172, 162]
        } else if h.is_multiple_of(19) {
            [118, 128, 104] // subtle lichen fleck
        } else {
            [154, 150, 142]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 22: Gold ore — stone matrix embedded with gleaming golden nuggets.
    fill_tile(&mut buf, TILE_GOLD_ORE, |x, y| {
        let h = hash2(x, y, 22);
        let nugget = matches!(
            (x, y),
            (3..=5, 3..=4)
                | (4, 5)
                | (10..=12, 6..=8)
                | (11, 5)
                | (5..=7, 11..=12)
                | (12..=13, 12..=13)
        );
        if nugget {
            let bright = (x + y) % 2 == 0;
            let base = if bright {
                [252, 222, 88]
            } else {
                [218, 166, 36]
            };
            jitter_rgb(base, h, 8)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 23: Crystal — faceted glowing cyan-aqua prism with luminous white core.
    fill_tile(&mut buf, TILE_CRYSTAL, |x, y| {
        let h = hash2(x, y, 23);
        let dx = (x as i32 - 7).abs();
        let dy = (y as i32 - 7).abs();
        let manhattan = dx + dy;
        let facet = (x + y * 2) % 5 == 0;
        let base = if manhattan <= 3 {
            [216, 255, 255]
        } else if manhattan <= 6 || facet {
            [86, 244, 252]
        } else if x == 0 || y == 0 || x == 15 || y == 15 {
            [32, 156, 186]
        } else {
            [48, 206, 226]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 24: Clay — smooth mottled swamp clay.
    fill_tile(&mut buf, TILE_CLAY, |x, y| {
        let h = hash2(x, y, 24);
        let mottle = (x / 2 + y / 2) % 3;
        let base = match mottle {
            0 => [102, 108, 96],
            1 => [114, 120, 108],
            _ => [92, 96, 86],
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 25: Beacon core — ornate gilded frame with radiant amber-white energy core.
    fill_tile(&mut buf, TILE_BEACON_CORE, |x, y| {
        let h = hash2(x, y, 25);
        let d = (x as i32 - 7).abs().max((y as i32 - 7).abs());
        let base = if d <= 2 {
            [255, 250, 214]
        } else if d <= 4 {
            [255, 214, 78]
        } else if d == 5 {
            [186, 126, 28]
        } else if d == 6 {
            [236, 184, 54]
        } else {
            [132, 92, 26]
        };
        jitter_rgb(base, h, 5)
    });

    // Tile 26: Birch wood top — pale creamy rings with bright white bark rim.
    fill_tile(&mut buf, TILE_BIRCH_WOOD_TOP, |x, y| {
        let h = hash2(x, y, 26);
        let d = (x as i32 - 7).abs().max((y as i32 - 7).abs());
        let base = if d >= 7 {
            [228, 226, 220]
        } else if d % 2 == 0 {
            [210, 186, 142]
        } else {
            [188, 162, 118]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 27: Birch wood side — iconic white bark with dark horizontal lenticels.
    fill_tile(&mut buf, TILE_BIRCH_WOOD_SIDE, |x, y| {
        let h = hash2(x, y, 27);
        let knot = (y == 3 && (2..=6).contains(&x))
            || (y == 7 && (9..=13).contains(&x))
            || (y == 11 && (4..=7).contains(&x))
            || (y == 14 && (10..=14).contains(&x));
        let base = if knot {
            [54, 52, 50]
        } else if y % 4 == 1 && h.is_multiple_of(5) {
            [176, 174, 168]
        } else {
            [234, 232, 224]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 28: Birch leaves — bright sunlit spring green.
    fill_tile(&mut buf, TILE_BIRCH_LEAVES, |x, y| {
        let h = hash2(x, y, 28);
        let pat = ((x * 5 + y * 9) ^ (h as usize)) % 7;
        let base = match pat {
            0 | 1 => [72, 134, 54],
            2..=4 => [102, 168, 70],
            _ => [136, 198, 92],
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 29: Palm wood top — warm fibrous palm cross-section.
    fill_tile(&mut buf, TILE_PALM_WOOD_TOP, |x, y| {
        let h = hash2(x, y, 29);
        let d = (x as i32 - 7).abs().max((y as i32 - 7).abs());
        let base = if d >= 7 {
            [122, 88, 54]
        } else {
            [168, 132, 84]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 30: Palm wood side — horizontal ringed tropical trunk segments.
    fill_tile(&mut buf, TILE_PALM_WOOD_SIDE, |x, y| {
        let h = hash2(x, y, 30);
        let base = if y % 3 == 0 {
            [102, 72, 42]
        } else if y % 3 == 1 {
            [154, 118, 72]
        } else {
            [134, 100, 58]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 31: Palm leaves — vibrant tropical frond green.
    fill_tile(&mut buf, TILE_PALM_LEAVES, |x, y| {
        let h = hash2(x, y, 31);
        let base = if (x + y) % 4 == 0 {
            [42, 124, 48]
        } else if (x + y) % 4 == 2 {
            [78, 174, 68]
        } else {
            [58, 152, 56]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 32: Gravel — multi-toned rounded river pebbles.
    fill_tile(&mut buf, TILE_GRAVEL, |x, y| {
        let h = hash2(x, y, 32);
        let cell = hash2(x / 2, y / 2, 320) % 5;
        let base = match cell {
            0 => [102, 98, 96],
            1 => [138, 134, 128],
            2 => [164, 158, 150],
            3 => [118, 112, 106],
            _ => [152, 146, 138],
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 33: Red sand — warm terracotta desert dunes.
    fill_tile(&mut buf, TILE_RED_SAND, |x, y| {
        let h = hash2(x, y, 33);
        let wave = (y * 2 + x / 3) % 6;
        let base = if wave <= 1 {
            [212, 118, 66]
        } else if wave == 4 {
            [180, 92, 48]
        } else {
            [198, 106, 58]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 34: Granite — speckled pinkish-grey igneous rock.
    fill_tile(&mut buf, TILE_GRANITE, |x, y| {
        let h = hash2(x, y, 34);
        let base = match h % 6 {
            0 => [192, 144, 128],
            1 | 2 => [156, 110, 96],
            3 => [124, 92, 84],
            4 => [212, 198, 192],
            _ => [146, 106, 94],
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 35: Deepslate — dark layered slate from deep underground.
    fill_tile(&mut buf, TILE_DEEPSLATE, |x, y| {
        let h = hash2(x, y, 35);
        let layer = (y / 2 + x / 5) % 4;
        let base = match layer {
            0 => [56, 60, 68],
            1 => [70, 74, 84],
            2 => [48, 52, 60],
            _ => [64, 68, 76],
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 36: Basalt — dark volcanic columnar stone.
    fill_tile(&mut buf, TILE_BASALT, |x, y| {
        let h = hash2(x, y, 36);
        let base = if x % 4 == 0 {
            [38, 40, 46]
        } else if x % 4 == 2 {
            [68, 70, 78]
        } else {
            [52, 54, 62]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 37: Dripstone — warm tan speleothem limestone.
    fill_tile(&mut buf, TILE_DRIPSTONE, |x, y| {
        let h = hash2(x, y, 37);
        let streak = (x % 3 == 1) && (y % 4 != 0);
        let base = if streak {
            [168, 142, 114]
        } else {
            [144, 118, 94]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 38: Coal ore — stone embedded with jet-black carbon chunks.
    fill_tile(&mut buf, TILE_COAL_ORE, |x, y| {
        let h = hash2(x, y, 38);
        if ore_cluster_mask(x, y) {
            jitter_rgb([30, 32, 36], h, 6)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 39: Iron ore — stone embedded with warm metallic rust-silver veins.
    fill_tile(&mut buf, TILE_IRON_ORE, |x, y| {
        let h = hash2(x, y, 39);
        if ore_cluster_mask(x, y) {
            let base = if (x + y) % 2 == 0 {
                [214, 178, 148]
            } else {
                [172, 134, 108]
            };
            jitter_rgb(base, h, 7)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 40: Copper ore — stone with orange copper & turquoise verdigris flecks.
    fill_tile(&mut buf, TILE_COPPER_ORE, |x, y| {
        let h = hash2(x, y, 40);
        if ore_cluster_mask(x, y) {
            let base = if (x + y) % 3 == 0 {
                [84, 186, 156]
            } else {
                [218, 122, 74]
            };
            jitter_rgb(base, h, 8)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 41: Diamond ore — dark deepslate sparkling with bright cyan diamonds.
    fill_tile(&mut buf, TILE_DIAMOND_ORE, |x, y| {
        let h = hash2(x, y, 41);
        if ore_cluster_mask(x, y) {
            let base = if (x + y) % 2 == 0 {
                [132, 246, 255]
            } else {
                [56, 206, 232]
            };
            jitter_rgb(base, h, 6)
        } else {
            jitter_rgb([62, 66, 76], h, 7)
        }
    });

    // Tile 42: Emerald ore — stone with rich faceted emerald gems.
    fill_tile(&mut buf, TILE_EMERALD_ORE, |x, y| {
        let h = hash2(x, y, 42);
        if ore_cluster_mask(x, y) {
            let base = if (x + y) % 2 == 0 {
                [76, 236, 124]
            } else {
                [28, 172, 78]
            };
            jitter_rgb(base, h, 6)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 43: Fossil stone — stone preserving pale spiral/rib fossil imprint.
    fill_tile(&mut buf, TILE_FOSSIL_STONE, |x, y| {
        let h = hash2(x, y, 43);
        let rib = (x == 7 && (3..=12).contains(&y))
            || ((y == 4 || y == 7 || y == 10) && (4..=10).contains(&x));
        if rib {
            jitter_rgb([228, 222, 204], h, 6)
        } else {
            stone_pixel(x, y, h)
        }
    });

    // Tile 44: Lava — incandescent orange-yellow magma veins with dark cooled crust.
    fill_tile(&mut buf, TILE_LAVA, |x, y| {
        let h = hash2(x, y, 44);
        let flow = ((x * 2 + y * 3) + (h as usize % 3)) % 9;
        let base = match flow {
            0 | 1 => [255, 228, 84],
            2..=4 => [252, 134, 28],
            5 | 6 => [216, 68, 18],
            _ => [138, 36, 16],
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 45: Pink coral — branching reef coral silhouette with transparent water gaps.
    fill_tile(&mut buf, TILE_CORAL_PINK, |x, y| {
        let h = hash2(x, y, 45);
        let stem = (6..=9).contains(&x) && y >= 9;
        let b1 = (2..=6).contains(&x) && (4..=10).contains(&y) && (x + y) >= 9;
        let b2 = (9..=13).contains(&x) && (3..=10).contains(&y) && (15 - x + y) >= 9;
        let b3 = (6..=9).contains(&x) && (2..=9).contains(&y);
        if !(stem || b1 || b2 || b3) || (y < 2) {
            return [0, 0, 0, 0];
        }
        let base = if (x + y * 2) % 5 == 0 {
            [184, 62, 122]
        } else {
            [246, 114, 174]
        };
        jitter_rgb(base, h, 10)
    });

    // Tile 46: Blue coral — branching sapphire reef fan with transparent gaps.
    fill_tile(&mut buf, TILE_CORAL_BLUE, |x, y| {
        let h = hash2(x, y, 46);
        let stem = (6..=9).contains(&x) && y >= 9;
        let b1 = (2..=6).contains(&x) && (3..=10).contains(&y) && (x + y) >= 8;
        let b2 = (9..=13).contains(&x) && (4..=10).contains(&y) && (15 - x + y) >= 9;
        let b3 = (6..=9).contains(&x) && (2..=9).contains(&y);
        if !(stem || b1 || b2 || b3) || y < 2 {
            return [0, 0, 0, 0];
        }
        let base = if (x * 2 + y) % 5 == 0 {
            [42, 86, 178]
        } else {
            [78, 152, 248]
        };
        jitter_rgb(base, h, 10)
    });

    // Tile 47: Kelp — waving emerald underwater frond silhouette (transparent background).
    fill_tile(&mut buf, TILE_KELP, |x, y| {
        let h = hash2(x, y, 47);
        let sway = ((y / 4) % 2) as i32;
        let stalk1 = (x as i32 - (5 + sway)).abs() <= 1;
        let stalk2 = (x as i32 - (11 - sway)).abs() <= 1 && y >= 2;
        let leaf = (y % 4 == 1) && ((x as i32 - (5 + sway)).abs() == 2 || (x as i32 - (11 - sway)).abs() == 2);
        if !(stalk1 || stalk2 || leaf) {
            return [0, 0, 0, 0];
        }
        let base = if leaf {
            [62, 172, 96]
        } else {
            [36, 136, 72]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 48: Packed ice — dense glacial blue-white icebergs.
    fill_tile(&mut buf, TILE_PACKED_ICE, |x, y| {
        let h = hash2(x, y, 48);
        let sheen = (x + y) % 9 == 0;
        let base = if sheen {
            [210, 238, 255]
        } else {
            [144, 198, 242]
        };
        jitter_rgb(base, h, 6)
    });

    // Tile 49: Red flower — realistic wild poppy silhouette with transparent air around stems/petals.
    fill_tile(&mut buf, TILE_RED_FLOWER, |x, y| {
        let h = hash2(x, y, 49);
        let petal1 = (4..=8).contains(&x) && (4..=8).contains(&y)
            && !((x == 4 || x == 8) && (y == 4 || y == 8));
        let petal2 = (9..=13).contains(&x) && (6..=10).contains(&y)
            && !((x == 9 || x == 13) && (y == 6 || y == 10));
        let stem = (x == 6 && y >= 8) || (x == 11 && y >= 10);
        let leaf = (y == 12 && (x == 5 || x == 7 || x == 10)) || (y == 13 && (x == 4 || x == 12));
        if petal1 || petal2 {
            let center = (x == 6 && y == 6) || (x == 11 && y == 8);
            let base = if center {
                [56, 36, 26]
            } else {
                [232, 44, 52]
            };
            jitter_rgb(base, h, 8)
        } else if stem || leaf {
            jitter_rgb([56, 146, 48], h, 8)
        } else {
            [0, 0, 0, 0]
        }
    });

    // Tile 50: Yellow flower — realistic golden dandelion tufts with transparent background.
    fill_tile(&mut buf, TILE_YELLOW_FLOWER, |x, y| {
        let h = hash2(x, y, 50);
        let bloom1 = (3..=7).contains(&x) && (5..=9).contains(&y)
            && !((x == 3 || x == 7) && (y == 5 || y == 9));
        let bloom2 = (9..=13).contains(&x) && (4..=8).contains(&y)
            && !((x == 9 || x == 13) && (y == 4 || y == 8));
        let stem = (x == 5 && y >= 9) || (x == 11 && y >= 8);
        let leaf = y == 13 && (x == 4 || x == 6 || x == 10 || x == 12);
        if bloom1 || bloom2 {
            jitter_rgb([254, 218, 46], h, 7)
        } else if stem || leaf {
            jitter_rgb([58, 148, 48], h, 8)
        } else {
            [0, 0, 0, 0]
        }
    });

    // Tile 51: Tall grass — slender curving grass blades with transparent sky gaps.
    fill_tile(&mut buf, TILE_TALL_GRASS, |x, y| {
        let h = hash2(x, y, 51);
        let b1 = y >= 5 && (x as i32 - (3 + (15 - y as i32) / 5)).abs() == 0;
        let b2 = y >= 3 && (x as i32 - (6 - (15 - y as i32) / 6)).abs() == 0;
        let b3 = y >= 4 && (x as i32 - (9 + (15 - y as i32) / 5)).abs() == 0;
        let b4 = y >= 6 && (x as i32 - (12 - (15 - y as i32) / 4)).abs() == 0;
        let base_tuft = y >= 13 && (2..=13).contains(&x) && (x % 2 == 0 || y == 15);
        if !(b1 || b2 || b3 || b4 || base_tuft) {
            return [0, 0, 0, 0];
        }
        let base = if y < 7 {
            [118, 198, 76]
        } else if y < 12 {
            [84, 168, 56]
        } else {
            [56, 128, 42]
        };
        jitter_rgb(base, h, 8)
    });

    // Tile 52: Mushroom — realistic red-spotted toadstool silhouette with transparent background.
    fill_tile(&mut buf, TILE_MUSHROOM, |x, y| {
        let h = hash2(x, y, 52);
        let cap = ((4..=11).contains(&x) && (6..=10).contains(&y))
            || ((5..=10).contains(&x) && y == 5);
        let spot = (x == 6 && y == 7) || (x == 9 && y == 8) || (x == 8 && y == 6);
        let stem = (6..=9).contains(&x) && (11..=15).contains(&y);
        if spot {
            jitter_rgb([250, 246, 238], h, 4)
        } else if cap {
            jitter_rgb([214, 44, 40], h, 7)
        } else if stem {
            jitter_rgb([232, 220, 198], h, 6)
        } else {
            [0, 0, 0, 0]
        }
    });

    // Tile 53: Reeds — slender riverbank stalks with transparent gaps.
    fill_tile(&mut buf, TILE_REEDS, |x, y| {
        let h = hash2(x, y, 53);
        let stalk = x == 3 || x == 4 || x == 8 || x == 12 || x == 13;
        let leaf = (y == 6 && (x == 5 || x == 11)) || (y == 10 && (x == 7 || x == 9));
        if !(stalk || leaf) {
            return [0, 0, 0, 0];
        }
        let node = stalk && y % 5 == 0;
        let base = if node {
            [154, 184, 92]
        } else {
            [82, 152, 58]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 54: Lily pad — round floating pad with V-notch and transparent water corners.
    fill_tile(&mut buf, TILE_LILY_PAD, |x, y| {
        let h = hash2(x, y, 54);
        let dx = x as i32 - 7;
        let dy = y as i32 - 7;
        let in_pad = dx * dx + dy * dy <= 44 && !(dx > 1 && dy.abs() <= 1);
        if !in_pad {
            return [0, 0, 0, 0];
        }
        let base = if dx.abs() <= 1 && dy.abs() <= 1 {
            [92, 170, 64]
        } else if dx * dx + dy * dy >= 34 {
            [36, 108, 40]
        } else {
            [52, 138, 50]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 55: Timber planks — warm cabin & mineshaft horizontal wood boards.
    fill_tile(&mut buf, TILE_PLANKS, |x, y| {
        let h = hash2(x, y, 55);
        let seam = y % 4 == 0 || ((y / 4) % 2 == 0 && x == 8) || ((y / 4) % 2 == 1 && x == 2);
        let base = if seam {
            [116, 82, 48]
        } else if y % 4 == 1 {
            [184, 142, 92]
        } else {
            [164, 122, 76]
        };
        jitter_rgb(base, h, 7)
    });

    // Tile 56: Rail track — timber ties & metallic rails with transparent gaps between ties.
    fill_tile(&mut buf, TILE_RAIL_TRACK, |x, y| {
        let h = hash2(x, y, 56);
        let rail = x == 3 || x == 4 || x == 11 || x == 12;
        let tie = (y % 4 == 1 || y % 4 == 2) && (1..=14).contains(&x);
        if rail {
            jitter_rgb([198, 206, 218], h, 6)
        } else if tie {
            jitter_rgb([132, 94, 56], h, 6)
        } else {
            [0, 0, 0, 0]
        }
    });

    // Tile 57: Lantern — warm glowing iron-framed cabin & lighthouse lamp.
    fill_tile(&mut buf, TILE_LANTERN, |x, y| {
        let h = hash2(x, y, 57);
        let frame = x <= 1 || x >= 14 || y <= 1 || y >= 14 || x == 7 || y == 7;
        let base = if frame {
            [56, 62, 72]
        } else if (4..=11).contains(&x) && (4..=11).contains(&y) {
            [255, 236, 154]
        } else {
            [246, 184, 68]
        };
        jitter_rgb(base, h, 5)
    });

    buf
}

#[inline]
fn ore_cluster_mask(x: usize, y: usize) -> bool {
    matches!(
        (x, y),
        (3..=5, 3..=4)
            | (4, 5)
            | (10..=12, 5..=7)
            | (11, 8)
            | (4..=6, 11..=12)
            | (12..=13, 12..=13)
    )
}

fn fill_tile<F>(buf: &mut [u8], tile_idx: u16, mut f: F)
where
    F: FnMut(usize, usize) -> [u8; 4],
{
    let idx = tile_idx as usize;
    let col = idx % ATLAS_COLS;
    let row = idx / ATLAS_COLS;
    let ox = col * TILE_SIZE;
    let oy = row * TILE_SIZE;
    for ty in 0..TILE_SIZE {
        for tx in 0..TILE_SIZE {
            let rgba = f(tx, ty);
            let off = ((oy + ty) * ATLAS_WIDTH + (ox + tx)) * 4;
            buf[off..off + 4].copy_from_slice(&rgba);
        }
    }
}

#[inline]
fn dirt_pixel(x: usize, y: usize, h: u64) -> [u8; 4] {
    let pebble = h.is_multiple_of(17);
    let base = if pebble {
        [152, 134, 114]
    } else if (x + y * 3) % 5 == 0 {
        [104, 70, 44]
    } else {
        [126, 84, 54]
    };
    jitter_rgb(base, h, 9)
}

#[inline]
fn stone_pixel(x: usize, y: usize, h: u64) -> [u8; 4] {
    let crack = (y == 4 && (2..=9).contains(&x)) || (y == 11 && (6..=13).contains(&x));
    let base = if crack {
        [106, 108, 114]
    } else if (x + y * 2) % 6 == 0 {
        [152, 155, 160]
    } else {
        [136, 139, 144]
    };
    jitter_rgb(base, h, 9)
}

#[inline]
fn jitter_rgb(base: [u8; 3], h: u64, amp: i32) -> [u8; 4] {
    let d = ((h >> 8) % (amp as u64 * 2 + 1)) as i32 - amp;
    [
        (base[0] as i32 + d).clamp(0, 255) as u8,
        (base[1] as i32 + d).clamp(0, 255) as u8,
        (base[2] as i32 + d).clamp(0, 255) as u8,
        255,
    ]
}

#[inline]
fn hash2(x: usize, y: usize, salt: u32) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= (salt as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockRegistry;

    #[test]
    fn atlas_has_expected_size_and_non_flat_textures() {
        let pixels = build_atlas_pixels();
        assert_eq!(pixels.len(), ATLAS_WIDTH * ATLAS_HEIGHT * 4);

        // Verify Grass Side tile has distinct pixel colors (green fringe + brown dirt).
        let mut unique = std::collections::HashSet::new();
        let col = (TILE_GRASS_SIDE as usize) % ATLAS_COLS;
        let row = (TILE_GRASS_SIDE as usize) / ATLAS_COLS;
        for ty in 0..TILE_SIZE {
            for tx in 0..TILE_SIZE {
                let off = ((row * TILE_SIZE + ty) * ATLAS_WIDTH + (col * TILE_SIZE + tx)) * 4;
                unique.insert([pixels[off], pixels[off + 1], pixels[off + 2]]);
            }
        }
        assert!(
            unique.len() > 8,
            "expected rich pixel-art variation in grass side tile, found {} unique colors",
            unique.len()
        );
    }

    #[test]
    fn rotating_schematic_renders_textured_cube_pixels() {
        let registry = BlockRegistry::default();
        let atlas = BlockTextureAtlas {
            atlas_handle: Handle::default(),
            pixels: build_atlas_pixels(),
        };
        let mut buf = vec![0u8; 48 * 48 * 4];
        atlas.render_rotating_schematic(
            &mut buf,
            48,
            registry.get(BlockId::CRYSTAL),
            0.7,
            0.5,
            0.0,
            1.2,
            false,
        );
        let opaque_pixels = buf.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count();
        assert!(
            opaque_pixels > 400,
            "expected rotating 3D schematic cube to fill center pixels, got {opaque_pixels}"
        );
    }
}
