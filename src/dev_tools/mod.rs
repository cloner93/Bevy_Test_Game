//! Developer Mode (`F3` or Settings Panel): full-map reveal, movement trail,
//! chunk border wireframes, wildlife/landmark debug gizmos, and instant teleportation.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::exploration::ExplorationState;
use crate::player::Player;
use crate::wildlife::{AiState, Wildlife};
use crate::world::{CHUNK_SIZE_I32, world_to_chunk_pos};
use crate::worldgen::{ActiveGenerator, TerrainGenerator};

const MAX_TRAIL_POINTS: usize = 400;
const MIN_TRAIL_STEP_SQ: f32 = 1.2 * 1.2;

/// Master Developer Mode state and individual debug/inspection toggles.
#[derive(Resource, Debug)]
pub struct DevToolsState {
    /// Master switch (`F3` or Settings Panel). When `false`, all dev overlays are hidden.
    pub enabled: bool,
    /// Reveals the entire world map & minimap (bypasses fog-of-war and shows all landmarks).
    pub reveal_full_map: bool,
    /// Records and renders the player's movement trail in 3D and on the maps.
    pub show_movement_trail: bool,
    /// Renders a 3D wireframe around the player's current `16x16x16` chunk.
    pub show_chunk_borders: bool,
    /// Renders wildlife AI state/heading arrows and distant landmark debug pillars.
    pub show_entity_debug: bool,
    /// Recorded player world-space breadcrumbs (oldest to newest).
    pub trail: VecDeque<Vec3>,
}

impl Default for DevToolsState {
    fn default() -> Self {
        Self {
            enabled: false,
            reveal_full_map: true,
            show_movement_trail: true,
            show_chunk_borders: false,
            show_entity_debug: false,
            trail: VecDeque::with_capacity(MAX_TRAIL_POINTS),
        }
    }
}

impl DevToolsState {
    /// Clears all recorded movement path points.
    pub fn clear_trail(&mut self) {
        self.trail.clear();
    }

    /// Appends `pos` to the trail if it moved far enough from the last recorded point.
    pub fn push_trail_point(&mut self, pos: Vec3) {
        let should_push = self
            .trail
            .back()
            .is_none_or(|last| last.distance_squared(pos) >= MIN_TRAIL_STEP_SQ);
        if should_push {
            if self.trail.len() >= MAX_TRAIL_POINTS {
                self.trail.pop_front();
            }
            self.trail.push_back(pos);
        }
    }
}

/// Safely teleports the player to `target_xz`, placing them above surface/sea level.
pub fn teleport_player_safely(
    target_xz: Vec2,
    terrain_gen: &dyn TerrainGenerator,
    sea_level: i32,
    half_extents_y: f32,
    player: &mut Player,
    tf: &mut Transform,
) {
    let wx = target_xz.x.floor() as i32;
    let wz = target_xz.y.floor() as i32;
    let surface_y = terrain_gen.surface_height(wx, wz).max(sea_level);
    tf.translation = Vec3::new(
        target_xz.x,
        surface_y as f32 + 1.0 + half_extents_y + 2.0,
        target_xz.y,
    );
    player.velocity = Vec3::ZERO;
    player.grounded = false;
}

fn toggle_dev_mode_shortcut(
    keys: Res<ButtonInput<KeyCode>>,
    mut dev: ResMut<DevToolsState>,
    mut exploration: Option<ResMut<ExplorationState>>,
) {
    if keys.just_pressed(KeyCode::F3) {
        dev.enabled = !dev.enabled;
        if let Some(exp) = exploration.as_mut() {
            exp.map_dirty = true;
        }
    }
}

fn record_movement_trail(
    mut dev: ResMut<DevToolsState>,
    player_q: Query<&Transform, With<Player>>,
) {
    if !dev.enabled || !dev.show_movement_trail {
        return;
    }
    if let Ok(tf) = player_q.single() {
        // Store slightly above boots so the 3D trail hovers cleanly above ground blocks.
        dev.push_trail_point(tf.translation - Vec3::new(0.0, 0.55, 0.0));
    }
}

fn draw_dev_gizmos(
    dev: Res<DevToolsState>,
    terrain_gen: Res<ActiveGenerator>,
    player_q: Query<&Transform, With<Player>>,
    wildlife_q: Query<(&Wildlife, &Transform)>,
    mut gizmos: Gizmos,
) {
    if !dev.enabled {
        return;
    }
    let Ok(player_tf) = player_q.single() else {
        return;
    };

    // 1. 3D Movement Trail.
    if dev.show_movement_trail && dev.trail.len() >= 2 {
        gizmos.linestrip(
            dev.trail.iter().copied(),
            Color::srgba(0.24, 0.96, 0.62, 0.92),
        );
    }

    // 2. Current 16x16x16 Chunk Wireframe Borders.
    if dev.show_chunk_borders {
        let chunk = world_to_chunk_pos(player_tf.translation.floor().as_ivec3());
        let origin = (chunk * CHUNK_SIZE_I32).as_vec3();
        let center = origin + Vec3::splat(CHUNK_SIZE_I32 as f32 * 0.5);
        gizmos.cube(
            Transform::from_translation(center).with_scale(Vec3::splat(CHUNK_SIZE_I32 as f32)),
            Color::srgba(1.0, 0.85, 0.20, 0.85),
        );
        // Vertical corner guide columns spanning full chunk column height.
        for &(ox, oz) in &[
            (0.0, 0.0),
            (16.0, 0.0),
            (0.0, 16.0),
            (16.0, 16.0),
        ] {
            gizmos.line(
                Vec3::new(origin.x + ox, -32.0, origin.z + oz),
                Vec3::new(origin.x + ox, 80.0, origin.z + oz),
                Color::srgba(0.35, 0.72, 1.0, 0.45),
            );
        }
    }

    // 3. Wildlife AI State / Heading Indicators & Distant Landmark Pillars.
    if dev.show_entity_debug {
        for (w, wtf) in &wildlife_q {
            let color = match w.ai_state() {
                AiState::IdleGrazing => Color::srgb(0.32, 0.92, 0.44),
                AiState::Wandering => Color::srgb(0.36, 0.74, 1.0),
                AiState::Fleeing => Color::srgb(1.0, 0.30, 0.28),
            };
            let top = wtf.translation + Vec3::Y * 1.8;
            let dir = Vec3::new(-w.heading().sin(), 0.0, -w.heading().cos());
            gizmos.line(wtf.translation + Vec3::Y * 0.4, top, color);
            gizmos.line(top, top + dir * 1.4, color);
        }

        let px = player_tf.translation.x.floor() as i32;
        let pz = player_tf.translation.z.floor() as i32;
        let min_xz = IVec2::new(px - 220, pz - 220);
        let max_xz = IVec2::new(px + 220, pz + 220);
        for lm in terrain_gen.0.landmarks_in_bounds(min_xz, max_xz) {
            let x = lm.position.x as f32 + 0.5;
            let z = lm.position.z as f32 + 0.5;
            gizmos.line(
                Vec3::new(x, lm.position.y as f32, z),
                Vec3::new(x, 115.0, z),
                Color::srgba(1.0, 0.45, 0.95, 0.78),
            );
        }
    }
}

/// Plugin registering Developer Mode state, shortcut (`F3`), trail recording, and 3D gizmos.
pub struct DevToolsPlugin;

impl Plugin for DevToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DevToolsState>().add_systems(
            Update,
            (
                toggle_dev_mode_shortcut,
                record_movement_trail,
                draw_dev_gizmos,
            )
                .chain(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::DefaultTerrainGenerator;

    #[test]
    fn trail_records_spaced_points_and_caps_length() {
        let mut dev = DevToolsState::default();
        dev.push_trail_point(Vec3::ZERO);
        dev.push_trail_point(Vec3::new(0.2, 0.0, 0.0)); // too close, ignored
        assert_eq!(dev.trail.len(), 1);

        dev.push_trail_point(Vec3::new(3.0, 0.0, 0.0));
        assert_eq!(dev.trail.len(), 2);

        for i in 0..(MAX_TRAIL_POINTS + 50) {
            dev.push_trail_point(Vec3::new(i as f32 * 5.0, 0.0, 0.0));
        }
        assert_eq!(dev.trail.len(), MAX_TRAIL_POINTS);
    }

    #[test]
    fn teleport_player_safely_places_player_above_terrain() {
        let terrain_gen = DefaultTerrainGenerator::new(42, 12, 22.0, 0.011);
        let mut player = Player::default();
        let mut tf = Transform::default();
        teleport_player_safely(Vec2::new(120.0, -80.0), &terrain_gen, 12, 0.9, &mut player, &mut tf);
        let expected_floor = terrain_gen.surface_height(120, -80).max(12) as f32;
        assert!(tf.translation.y > expected_floor + 1.0);
    }
}
