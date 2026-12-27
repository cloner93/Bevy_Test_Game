//! Pure CPU top-down pixel rasterizer for the live minimap and fullscreen World Map.

use bevy::prelude::*;

use crate::blocks::BlockRegistry;
use crate::dev_tools::DevToolsState;
use crate::exploration::{ExplorationState, MAP_CELL_SIZE};
use crate::worldgen::TerrainGenerator;

/// Renders the fog-of-war terrain (or full dev reveal), hillshade, movement trail,
/// landmarks, scan ring, waypoint, and player arrow into an `RGBA8` buffer (`size * size * 4`).
#[allow(clippy::too_many_arguments)]
pub fn render_map_buffer(
    buf: &mut [u8],
    size: usize,
    center_cell: Vec2,
    cells_per_pixel: f32,
    state: &ExplorationState,
    player_xz: Vec2,
    player_yaw: f32,
    pulse_phase: f32,
    dev_tools: Option<&DevToolsState>,
    dev_world_sampler: Option<(&dyn TerrainGenerator, &BlockRegistry)>,
) {
    let half = size as f32 * 0.5;
    let max_i = size as i32 - 1;

    for py in 0..size {
        let cell_z = (center_cell.y + (py as f32 - half) * cells_per_pixel).floor() as i32;
        for px in 0..size {
            let cell_x = (center_cell.x + (px as f32 - half) * cells_per_pixel).floor() as i32;
            let key = IVec2::new(cell_x, cell_z);

            let rgba = if let Some(cell) = state.explored_cells.get(&key) {
                let mut c = cell.color;
                // NW-to-SE hillshade for crisp topographic readability.
                if let Some(nw) = state.explored_cells.get(&IVec2::new(cell_x - 1, cell_z - 1)) {
                    let dh = cell.height - nw.height;
                    let shade: i32 = if dh > 0 {
                        14.min(dh as i32 * 6)
                    } else if dh < 0 {
                        (-14).max(dh as i32 * 6)
                    } else {
                        0
                    };
                    c[0] = (c[0] as i32 + shade).clamp(0, 255) as u8;
                    c[1] = (c[1] as i32 + shade).clamp(0, 255) as u8;
                    c[2] = (c[2] as i32 + shade).clamp(0, 255) as u8;
                }

                // Soft fog-edge vignette around unexplored borders (skipped in dev full-map mode).
                if dev_world_sampler.is_none() {
                    let touches_fog =
                        !state.explored_cells.contains_key(&IVec2::new(cell_x - 1, cell_z))
                            || !state.explored_cells.contains_key(&IVec2::new(cell_x + 1, cell_z))
                            || !state.explored_cells.contains_key(&IVec2::new(cell_x, cell_z - 1))
                            || !state.explored_cells.contains_key(&IVec2::new(cell_x, cell_z + 1));
                    if touches_fog {
                        c[0] = (c[0] as u16 * 78 / 100) as u8;
                        c[1] = (c[1] as u16 * 78 / 100) as u8;
                        c[2] = (c[2] as u16 * 78 / 100) as u8;
                    }
                }
                c
            } else if let Some((terrain_gen, registry)) = dev_world_sampler {
                let wx = cell_x * MAP_CELL_SIZE + MAP_CELL_SIZE / 2;
                let wz = cell_z * MAP_CELL_SIZE + MAP_CELL_SIZE / 2;
                let (_, block, _) = terrain_gen.map_surface_sample(wx, wz);
                let mut c = registry.map_color_rgba8(block);
                c[0] = (c[0] as u16 * 82 / 100) as u8;
                c[1] = (c[1] as u16 * 82 / 100) as u8;
                c[2] = (c[2] as u16 * 86 / 100) as u8;
                c
            } else if cell_x.rem_euclid(16) == 0 || cell_z.rem_euclid(16) == 0 {
                [20, 26, 38, 245]
            } else {
                [13, 17, 25, 245]
            };

            let off = (py * size + px) * 4;
            buf[off..off + 4].copy_from_slice(&rgba);
        }
    }

    let to_pixel = |world_xz: Vec2| -> (i32, i32) {
        let cell = world_xz / (MAP_CELL_SIZE as f32);
        let px = ((cell.x - center_cell.x) / cells_per_pixel + half).round() as i32;
        let py = ((cell.y - center_cell.y) / cells_per_pixel + half).round() as i32;
        (px, py)
    };

    // Developer Mode: plot movement trail breadcrumbs onto the map.
    if let Some(dev) = dev_tools
        && dev.enabled
        && dev.show_movement_trail
    {
        for pt in &dev.trail {
            let (tx, ty) = to_pixel(Vec2::new(pt.x, pt.z));
            if (0..=max_i).contains(&tx) && (0..=max_i).contains(&ty) {
                set_px(buf, size, tx, ty, [62, 246, 158, 255]);
            }
        }
    }

    // Developer Mode: show ALL undiscovered landmarks in visible map bounds (magenta diamonds).
    if let Some((terrain_gen, _)) = dev_world_sampler {
        let span_blocks = (half * cells_per_pixel * MAP_CELL_SIZE as f32).ceil() as i32 + 32;
        let center_w = (center_cell * MAP_CELL_SIZE as f32).as_ivec2();
        let min_xz = IVec2::new(center_w.x - span_blocks, center_w.y - span_blocks);
        let max_xz = IVec2::new(center_w.x + span_blocks, center_w.y + span_blocks);
        for lm in terrain_gen.landmarks_in_bounds(min_xz, max_xz) {
            if state.discovered_landmarks.contains_key(&lm.region) {
                continue;
            }
            let (lx, ly) = to_pixel(Vec2::new(
                lm.position.x as f32 + 0.5,
                lm.position.z as f32 + 0.5,
            ));
            if lx >= -4 && lx <= max_i + 4 && ly >= -4 && ly <= max_i + 4 {
                draw_diamond(buf, size, lx, ly, 3, [24, 10, 26, 255]);
                draw_diamond(buf, size, lx, ly, 2, [248, 104, 236, 255]);
            }
        }
    }

    // Discovered landmarks (gold diamond with dark outline).
    for lm in state.discovered_landmarks.values() {
        let (lx, ly) = to_pixel(Vec2::new(
            lm.position.x as f32 + 0.5,
            lm.position.z as f32 + 0.5,
        ));
        if lx >= -4 && lx <= max_i + 4 && ly >= -4 && ly <= max_i + 4 {
            draw_diamond(buf, size, lx, ly, 4, [20, 18, 10, 255]);
            draw_diamond(buf, size, lx, ly, 3, [255, 212, 64, 255]);
        }
    }

    // Active scanner signal (pulsing amber ring, clamped to edges when out of view).
    if let Some(sig) = &state.scanned_signal {
        let (sx, sy) = to_pixel(Vec2::new(
            sig.landmark.position.x as f32 + 0.5,
            sig.landmark.position.z as f32 + 0.5,
        ));
        let cx = sx.clamp(5, max_i - 5);
        let cy = sy.clamp(5, max_i - 5);
        let radius = 4 + ((pulse_phase.sin() * 0.5 + 0.5) * 3.0).round() as i32;
        draw_ring(buf, size, cx, cy, radius, [255, 150, 42, 255]);
        draw_diamond(buf, size, cx, cy, 2, [255, 198, 92, 255]);
    }

    // Custom waypoint (cyan diamond, clamped to edges when outside minimap).
    if let Some(wp) = &state.custom_waypoint {
        let (wx, wy) = to_pixel(wp.world_xz);
        let cx = wx.clamp(4, max_i - 4);
        let cy = wy.clamp(4, max_i - 4);
        draw_diamond(buf, size, cx, cy, 4, [12, 28, 34, 255]);
        draw_diamond(buf, size, cx, cy, 3, [64, 238, 255, 255]);
    }

    // Player directional arrow pointing along yaw forward vector.
    let (px, py) = to_pixel(player_xz);
    let forward = Vec2::new(-player_yaw.sin(), -player_yaw.cos());
    draw_arrow(buf, size, px, py, forward);
}

#[inline]
fn set_px(buf: &mut [u8], size: usize, x: i32, y: i32, color: [u8; 4]) {
    if x >= 0 && y >= 0 && (x as usize) < size && (y as usize) < size {
        let off = (y as usize * size + x as usize) * 4;
        buf[off..off + 4].copy_from_slice(&color);
    }
}

fn draw_diamond(buf: &mut [u8], size: usize, cx: i32, cy: i32, r: i32, color: [u8; 4]) {
    for dy in -r..=r {
        for dx in -r..=r {
            if dx.abs() + dy.abs() <= r {
                set_px(buf, size, cx + dx, cy + dy, color);
            }
        }
    }
}

fn draw_ring(buf: &mut [u8], size: usize, cx: i32, cy: i32, r: i32, color: [u8; 4]) {
    for dy in -r..=r {
        for dx in -r..=r {
            let d = dx * dx + dy * dy;
            if d >= (r - 1) * (r - 1) && d <= r * r + 1 {
                set_px(buf, size, cx + dx, cy + dy, color);
            }
        }
    }
}

fn draw_arrow(buf: &mut [u8], size: usize, cx: i32, cy: i32, dir: Vec2) {
    let f = dir.normalize_or(Vec2::NEG_Y);
    let r = Vec2::new(-f.y, f.x);
    let tip = Vec2::new(cx as f32, cy as f32) + f * 5.0;
    let left = Vec2::new(cx as f32, cy as f32) - f * 3.0 - r * 3.0;
    let right = Vec2::new(cx as f32, cy as f32) - f * 3.0 + r * 3.0;

    for dy in -5..=5 {
        for dx in -5..=5 {
            let p = Vec2::new((cx + dx) as f32, (cy + dy) as f32);
            if point_in_triangle(p, tip, left, right) {
                set_px(buf, size, cx + dx, cy + dy, [15, 20, 28, 255]);
            }
        }
    }
    let tip_in = Vec2::new(cx as f32, cy as f32) + f * 3.8;
    let left_in = Vec2::new(cx as f32, cy as f32) - f * 2.0 - r * 2.0;
    let right_in = Vec2::new(cx as f32, cy as f32) - f * 2.0 + r * 2.0;
    for dy in -4..=4 {
        for dx in -4..=4 {
            let p = Vec2::new((cx + dx) as f32, (cy + dy) as f32);
            if point_in_triangle(p, tip_in, left_in, right_in) {
                set_px(buf, size, cx + dx, cy + dy, [255, 255, 255, 255]);
            }
        }
    }
}

#[inline]
fn point_in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let s1 = (p - b).perp_dot(a - b);
    let s2 = (p - c).perp_dot(b - c);
    let s3 = (p - a).perp_dot(c - a);
    let has_neg = s1 < 0.0 || s2 < 0.0 || s3 < 0.0;
    let has_pos = s1 > 0.0 || s2 > 0.0 || s3 > 0.0;
    !(has_neg && has_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_map_buffer_draws_player_arrow_at_center() {
        let state = ExplorationState::default();
        let size = 32;
        let mut buf = vec![0u8; size * size * 4];
        render_map_buffer(
            &mut buf,
            size,
            Vec2::ZERO,
            1.0,
            &state,
            Vec2::ZERO,
            0.0,
            0.0,
            None,
            None,
        );
        let white_px = buf
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| **px == [255, 255, 255, 255])
            .count();
        assert!(white_px >= 4, "expected player arrow white pixels, got {white_px}");
    }
}
