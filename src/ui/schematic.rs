//! Software 3D voxel schematic renderer and isometric icon generator for UI previews.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::blocks::textures::{BlockTextureAtlas, TILE_SIZE};
use crate::blocks::{BlockDefinition, BlockId};

/// Parameters controlling an animated 3D schematic block render.
#[derive(Copy, Clone, Debug)]
pub struct SchematicRenderParams {
    pub yaw: f32,
    pub pitch: f32,
    pub bob_offset: f32,
    pub anim_time: f32,
    pub draw_backdrop: bool,
}

/// Writes a `16x16` orthographic face tile preview into an `RGBA8` buffer (`16 * 16 * 4`).
pub fn render_orthographic_face(
    atlas: &BlockTextureAtlas,
    buf: &mut [u8],
    def: &BlockDefinition,
    normal: IVec3,
) {
    for ty in 0..TILE_SIZE {
        for tx in 0..TILE_SIZE {
            let u = (tx as f32 + 0.5) / TILE_SIZE as f32;
            let v = (ty as f32 + 0.5) / TILE_SIZE as f32;
            let c = atlas.sample_block_face(def, normal, u, v);
            let off = (ty * TILE_SIZE + tx) * 4;
            buf[off..off + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// Renders a static isometric 3D block icon (`size x size`) for catalog table rows.
pub fn create_isometric_icon(
    atlas: &BlockTextureAtlas,
    def: &BlockDefinition,
    size: usize,
) -> Image {
    let mut buf = vec![0u8; size * size * 4];
    render_rotating_schematic(
        atlas,
        &mut buf,
        size,
        def,
        SchematicRenderParams {
            yaw: 0.785, // classic 45° isometric yaw
            pitch: 0.56, // classic isometric pitch
            bob_offset: 0.0,
            anim_time: 0.0,
            draw_backdrop: false,
        },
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
pub fn render_rotating_schematic(
    atlas: &BlockTextureAtlas,
    buf: &mut [u8],
    size: usize,
    def: &BlockDefinition,
    params: SchematicRenderParams,
) {
    let half = size as f32 * 0.5;
    let rot = Quat::from_rotation_x(params.pitch) * Quat::from_rotation_y(params.yaw);
    let inv_rot = rot.inverse();

    let is_luminous = matches!(
        def.id,
        BlockId::CRYSTAL | BlockId::BEACON_CORE | BlockId::LAVA | BlockId::LANTERN
    );
    let pulse = 0.5 + 0.5 * (params.anim_time * 3.2).sin();
    let aura_color = if def.id == BlockId::CRYSTAL {
        [40.0, 225.0, 240.0]
    } else if def.id == BlockId::LAVA {
        [255.0, 108.0, 28.0]
    } else {
        [255.0, 196.0, 56.0]
    };

    let light_dir = Vec3::new(0.45, 0.78, 0.55).normalize();

    for py in 0..size {
        for px in 0..size {
            let mut rgba = if params.draw_backdrop {
                schematic_backdrop_pixel(px, py, size, params.anim_time)
            } else {
                [0, 0, 0, 0]
            };

            let vx = (px as f32 + 0.5 - half) / (size as f32 * 0.44);
            let vy = -((py as f32 + 0.5 - half) / (size as f32 * 0.44)) - params.bob_offset;

            if params.draw_backdrop {
                let sx = vx / 0.85;
                let sy = (vy + 0.92 + params.bob_offset * 0.5) / 0.22;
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
                let tex = atlas.sample_block_face(def, normal, u, v);
                if tex[3] < 128 {
                    let off = (py * size + px) * 4;
                    buf[off..off + 4].copy_from_slice(&rgba);
                    continue;
                }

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

                let edge_dist = (u.min(1.0 - u)).min(v.min(1.0 - v));
                let edge_boost = if params.draw_backdrop && edge_dist < 0.055 {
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

/// Blueprint-style grid background with subtle animated scanline for the schematic stage.
#[inline]
fn schematic_backdrop_pixel(px: usize, py: usize, size: usize, anim_time: f32) -> [u8; 4] {
    let mut r: i32 = 12;
    let mut g: i32 = 17;
    let mut b: i32 = 27;

    if px.is_multiple_of(12) || py.is_multiple_of(12) {
        r += 7;
        g += 11;
        b += 18;
    }

    let mid = size / 2;
    if px == mid || py == mid {
        r += 4;
        g += 8;
        b += 14;
    }

    let scan_y = ((anim_time * 18.0) as usize) % size;
    if py == scan_y {
        r += 10;
        g += 20;
        b += 28;
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockRegistry;

    #[test]
    fn rotating_schematic_renders_textured_cube_pixels() {
        let registry = BlockRegistry::default();
        let atlas = BlockTextureAtlas::new_cpu_only();
        let mut buf = vec![0u8; 48 * 48 * 4];
        render_rotating_schematic(
            &atlas,
            &mut buf,
            48,
            registry.get(BlockId::CRYSTAL),
            SchematicRenderParams {
                yaw: 0.7,
                pitch: 0.5,
                bob_offset: 0.0,
                anim_time: 1.2,
                draw_backdrop: false,
            },
        );
        let opaque_pixels = buf.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count();
        assert!(
            opaque_pixels > 400,
            "expected rotating 3D schematic cube to fill center pixels, got {opaque_pixels}"
        );
    }
}
