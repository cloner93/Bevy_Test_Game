//! Fog-of-war exploration state, biome/landmark discovery tracking, scanner, and 3D beacons.

pub mod map_renderer;
pub mod map_ui;

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;

use crate::blocks::BlockRegistry;
use crate::core::{ActiveModal, ExplorationDirty, GameSet, RegenerateWorld};
use crate::player::Player;
use crate::worldgen::{ActiveGenerator, Biome, Landmark, POI_REGION_SIZE, TerrainGenerator};

/// World-space width and depth (in blocks) represented by a single fog-of-war map cell.
pub const MAP_CELL_SIZE: i32 = 4;

/// Default circular fog-of-war reveal radius measured in map cells (`15 * 4 = 60` blocks).
pub const REVEAL_RADIUS_CELLS: i32 = 15;

/// Horizontal distance (in blocks) at which a landmark is automatically discovered.
pub const LANDMARK_DISCOVERY_RADIUS: f32 = 28.0;

/// Half-width in POI regions scanned when searching for the nearest undiscovered landmark.
pub const SCAN_SEARCH_MAX_REGIONS: i32 = 6;

const TOAST_DURATION_SECS: f32 = 4.2;

/// Cached top-down surface data for a single revealed map cell.
#[derive(Copy, Clone, Debug)]
pub struct MapCell {
    pub color: [u8; 4],
    pub height: i16,
    pub biome: Biome,
}

/// Player-placed waypoint pinned on the map and projected into the compass and 3D world.
#[derive(Clone, Debug)]
pub struct Waypoint {
    pub world_xz: Vec2,
    pub label: String,
}

/// Active scanner target pointing toward an undiscovered landmark.
#[derive(Clone, Debug)]
pub struct ScannedSignal {
    pub landmark: Landmark,
    pub pulse_time: f32,
}

/// Transient HUD notification shown when discovering a biome, landmark, or scanner ping.
#[derive(Clone, Debug)]
pub struct DiscoveryToast {
    pub category: &'static str,
    pub title: String,
    pub subtitle: String,
    pub accent: Color,
    pub remaining_secs: f32,
}

/// UI camera state for the fullscreen interactive World Map (`M`).
#[derive(Resource, Debug)]
pub struct WorldMapState {
    pub pan_offset_cells: Vec2,
    /// Map cells per pixel on the fullscreen World Map (`0.5` zoomed in .. `4.0` zoomed out).
    pub zoom: f32,
}

impl Default for WorldMapState {
    fn default() -> Self {
        Self {
            pan_offset_cells: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

/// Authoritative exploration progress, fog-of-war cache, and active navigation targets.
#[derive(Resource, Debug)]
pub struct ExplorationState {
    pub explored_cells: HashMap<IVec2, MapCell>,
    pub discovered_biomes: HashSet<Biome>,
    pub discovered_landmarks: HashMap<IVec2, Landmark>,
    /// Region keys ordered most-recently-discovered first.
    pub discovery_order: Vec<IVec2>,
    pub current_biome: Biome,
    pub custom_waypoint: Option<Waypoint>,
    pub scanned_signal: Option<ScannedSignal>,
    pub active_toast: Option<DiscoveryToast>,
    pub pending_toasts: VecDeque<DiscoveryToast>,
    pub map_dirty: bool,
    pub last_player_cell: Option<IVec2>,
}

impl Default for ExplorationState {
    fn default() -> Self {
        Self {
            explored_cells: HashMap::new(),
            discovered_biomes: HashSet::new(),
            discovered_landmarks: HashMap::new(),
            discovery_order: Vec::new(),
            current_biome: Biome::Plains,
            custom_waypoint: None,
            scanned_signal: None,
            active_toast: None,
            pending_toasts: VecDeque::new(),
            map_dirty: true,
            last_player_cell: None,
        }
    }
}

impl ExplorationState {
    /// Clears all exploration progress, fog-of-war cells, waypoints, and queued toasts.
    pub fn reset(&mut self) {
        self.explored_cells.clear();
        self.discovered_biomes.clear();
        self.discovered_landmarks.clear();
        self.discovery_order.clear();
        self.current_biome = Biome::Plains;
        self.custom_waypoint = None;
        self.scanned_signal = None;
        self.active_toast = None;
        self.pending_toasts.clear();
        self.last_player_cell = None;
        self.map_dirty = true;
    }

    /// Queues a discovery banner notification.
    pub fn push_toast(&mut self, category: &'static str, title: String, subtitle: String, accent: Color) {
        let toast = DiscoveryToast {
            category,
            title,
            subtitle,
            accent,
            remaining_secs: TOAST_DURATION_SECS,
        };
        if self.active_toast.is_none() {
            self.active_toast = Some(toast);
        } else {
            self.pending_toasts.push_back(toast);
        }
    }

    /// Reveals all fog-of-war cells within a circular radius around `player_xz`.
    ///
    /// Returns the number of newly uncovered cells.
    pub fn reveal_around(
        &mut self,
        player_xz: Vec2,
        radius_cells: i32,
        terrain_gen: &dyn TerrainGenerator,
        registry: &BlockRegistry,
    ) -> usize {
        let center = world_xz_to_cell(player_xz);
        let r2 = radius_cells * radius_cells;
        let mut added = 0usize;

        for dz in -radius_cells..=radius_cells {
            for dx in -radius_cells..=radius_cells {
                if dx * dx + dz * dz > r2 {
                    continue;
                }
                let cell = IVec2::new(center.x + dx, center.y + dz);
                if self.explored_cells.contains_key(&cell) {
                    continue;
                }
                let wx = cell.x * MAP_CELL_SIZE + MAP_CELL_SIZE / 2;
                let wz = cell.y * MAP_CELL_SIZE + MAP_CELL_SIZE / 2;
                let (height, top_block, biome) = terrain_gen.map_surface_sample(wx, wz);
                self.explored_cells.insert(
                    cell,
                    MapCell {
                        color: registry.map_color_rgba8(top_block),
                        height: height.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                        biome,
                    },
                );
                added += 1;
            }
        }

        if added > 0 {
            self.map_dirty = true;
        }
        added
    }

    /// Scans nearby regions for the closest undiscovered landmark and locks the scanner signal onto it.
    pub fn scan_nearest_undiscovered(
        &mut self,
        player_xz: Vec2,
        terrain_gen: &dyn TerrainGenerator,
    ) -> Option<Landmark> {
        let span = SCAN_SEARCH_MAX_REGIONS * POI_REGION_SIZE;
        let min_xz = IVec2::new(
            player_xz.x.floor() as i32 - span,
            player_xz.y.floor() as i32 - span,
        );
        let max_xz = IVec2::new(
            player_xz.x.floor() as i32 + span,
            player_xz.y.floor() as i32 + span,
        );

        let best = terrain_gen
            .landmarks_in_bounds(min_xz, max_xz)
            .into_iter()
            .filter(|lm| !self.discovered_landmarks.contains_key(&lm.region))
            .min_by(|a, b| {
                let da = Vec2::new(a.position.x as f32 + 0.5, a.position.z as f32 + 0.5)
                    .distance_squared(player_xz);
                let db = Vec2::new(b.position.x as f32 + 0.5, b.position.z as f32 + 0.5)
                    .distance_squared(player_xz);
                da.total_cmp(&db)
            });

        if let Some(lm) = best.clone() {
            let delta = Vec2::new(
                lm.position.x as f32 + 0.5 - player_xz.x,
                lm.position.z as f32 + 0.5 - player_xz.y,
            );
            let dist = delta.length().round() as i32;
            let dir = cardinal_label_for_delta(delta);
            self.scanned_signal = Some(ScannedSignal {
                landmark: lm.clone(),
                pulse_time: 0.0,
            });
            self.push_toast(
                "SCANNER SIGNAL",
                lm.kind.label().to_string(),
                format!("~{dist}m {dir} · Explore to discover"),
                Color::srgb(1.0, 0.65, 0.20),
            );
            self.map_dirty = true;
        } else {
            self.push_toast(
                "SCANNER",
                "No Uncharted Sites Nearby".to_string(),
                "Travel farther to scan new regions".to_string(),
                Color::srgb(0.65, 0.72, 0.82),
            );
        }

        best
    }
}

/// Converts a world `(x, z)` coordinate into its fog-of-war map cell index.
#[inline]
pub fn world_xz_to_cell(world_xz: Vec2) -> IVec2 {
    IVec2::new(
        (world_xz.x.floor() as i32).div_euclid(MAP_CELL_SIZE),
        (world_xz.y.floor() as i32).div_euclid(MAP_CELL_SIZE),
    )
}

/// Signed horizontal bearing angle in `[-PI, PI]` relative to player yaw.
///
/// Positive angles lie to the player's right (clockwise from facing direction).
#[inline]
pub fn relative_bearing(player_yaw: f32, delta_xz: Vec2) -> f32 {
    let forward = Vec2::new(-player_yaw.sin(), -player_yaw.cos());
    let right = Vec2::new(player_yaw.cos(), -player_yaw.sin());
    delta_xz.dot(right).atan2(delta_xz.dot(forward))
}

/// Returns the closest 8-way compass label for horizontal world offset `delta_xz`.
pub fn cardinal_label_for_delta(delta_xz: Vec2) -> &'static str {
    // In Bevy's world space, -Z is North and +X is East.
    let north = -delta_xz.y;
    let east = delta_xz.x;
    let angle = east.atan2(north); // 0 = N, PI/2 = E, PI = S, -PI/2 = W
    let octant = (angle / std::f32::consts::FRAC_PI_4).round() as i32;
    match octant.rem_euclid(8) {
        0 => "N",
        1 => "NE",
        2 => "E",
        3 => "SE",
        4 => "S",
        5 => "SW",
        6 => "W",
        _ => "NW",
    }
}

fn update_exploration(
    time: Res<Time>,
    terrain_gen: Res<ActiveGenerator>,
    registry: Res<BlockRegistry>,
    mut exploration: ResMut<ExplorationState>,
    player_q: Query<(&Player, &Transform)>,
) {
    let Ok((player, tf)) = player_q.single() else {
        return;
    };

    let dt = time.delta_secs();
    let player_xz = Vec2::new(tf.translation.x, tf.translation.z);
    let px = tf.translation.x.floor() as i32;
    let pz = tf.translation.z.floor() as i32;

    // Update current biome and trigger discovery toast the first time it is entered.
    let biome = terrain_gen.0.biome_at(px, pz);
    exploration.current_biome = biome;
    if exploration.discovered_biomes.insert(biome) {
        let count = exploration.discovered_biomes.len();
        exploration.push_toast(
            "NEW BIOME DISCOVERED",
            biome.name().to_string(),
            format!("Biomes found: {count}/{}", Biome::ALL.len()),
            biome.accent_color(),
        );
    }

    // Reveal circular fog-of-war area whenever entering a new map cell or starting fresh.
    let cur_cell = world_xz_to_cell(player_xz);
    if exploration.last_player_cell != Some(cur_cell) || exploration.explored_cells.is_empty() {
        let radius = if player.fly_mode {
            REVEAL_RADIUS_CELLS + 4
        } else {
            REVEAL_RADIUS_CELLS
        };
        exploration.reveal_around(player_xz, radius, terrain_gen.0.as_ref(), &registry);
        exploration.last_player_cell = Some(cur_cell);
    }

    // Check nearby landmarks for automatic discovery.
    let min_xz = IVec2::new(px - POI_REGION_SIZE, pz - POI_REGION_SIZE);
    let max_xz = IVec2::new(px + POI_REGION_SIZE, pz + POI_REGION_SIZE);
    for lm in terrain_gen.0.landmarks_in_bounds(min_xz, max_xz) {
        if exploration.discovered_landmarks.contains_key(&lm.region) {
            continue;
        }
        let lm_xz = Vec2::new(lm.position.x as f32 + 0.5, lm.position.z as f32 + 0.5);
        if lm_xz.distance(player_xz) <= LANDMARK_DISCOVERY_RADIUS {
            let region = lm.region;
            let name = lm.name.clone();
            let subtitle = format!("{} · {}, {}", lm.kind.label(), lm.position.x, lm.position.z);
            exploration.discovered_landmarks.insert(region, lm);
            exploration.discovery_order.insert(0, region);
            if exploration
                .scanned_signal
                .as_ref()
                .is_some_and(|s| s.landmark.region == region)
            {
                exploration.scanned_signal = None;
            }
            exploration.push_toast(
                "LANDMARK DISCOVERED",
                name,
                subtitle,
                Color::srgb(1.0, 0.82, 0.24),
            );
            exploration.map_dirty = true;
        }
    }

    // Tick discovery toast timer.
    if let Some(toast) = exploration.active_toast.as_mut() {
        toast.remaining_secs -= dt;
        if toast.remaining_secs <= 0.0 {
            exploration.active_toast = exploration.pending_toasts.pop_front();
        }
    } else if let Some(next) = exploration.pending_toasts.pop_front() {
        exploration.active_toast = Some(next);
    }

    // Tick scanner pulse timer.
    if let Some(sig) = exploration.scanned_signal.as_mut() {
        sig.pulse_time += dt;
    }
}

fn handle_scanner_input(
    keys: Res<ButtonInput<KeyCode>>,
    terrain_gen: Res<ActiveGenerator>,
    modal: Res<ActiveModal>,
    mut exploration: ResMut<ExplorationState>,
    player_q: Query<&Transform, With<Player>>,
) {
    if modal.any_open() {
        return;
    }
    if !keys.just_pressed(KeyCode::KeyX) {
        return;
    }
    let Ok(tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(tf.translation.x, tf.translation.z);
    exploration.scan_nearest_undiscovered(player_xz, terrain_gen.0.as_ref());
}

fn consume_exploration_dirty(
    mut reader: MessageReader<ExplorationDirty>,
    mut exploration: ResMut<ExplorationState>,
) {
    if reader.read().next().is_some() {
        exploration.map_dirty = true;
    }
}

fn on_regenerate_world(
    _trigger: On<RegenerateWorld>,
    mut exploration: ResMut<ExplorationState>,
) {
    exploration.reset();
}

fn draw_waypoint_beacon_gizmo(
    exploration: Res<ExplorationState>,
    player_q: Query<&Transform, With<Player>>,
    mut gizmos: Gizmos,
) {
    let Ok(tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(tf.translation.x, tf.translation.z);

    if let Some(wp) = &exploration.custom_waypoint
        && wp.world_xz.distance(player_xz) <= 350.0
    {
        let base = Vec3::new(wp.world_xz.x, -10.0, wp.world_xz.y);
        let top = Vec3::new(wp.world_xz.x, 120.0, wp.world_xz.y);
        let color = Color::srgba(0.24, 0.94, 1.0, 0.92);
        gizmos.line(base, top, color);
        let ring_y = tf.translation.y.max(20.0) + 12.0;
        let r = 1.6;
        let p0 = Vec3::new(wp.world_xz.x + r, ring_y, wp.world_xz.y);
        let p1 = Vec3::new(wp.world_xz.x, ring_y, wp.world_xz.y + r);
        let p2 = Vec3::new(wp.world_xz.x - r, ring_y, wp.world_xz.y);
        let p3 = Vec3::new(wp.world_xz.x, ring_y, wp.world_xz.y - r);
        gizmos.line(p0, p1, color);
        gizmos.line(p1, p2, color);
        gizmos.line(p2, p3, color);
        gizmos.line(p3, p0, color);
    }

    if let Some(sig) = &exploration.scanned_signal {
        let lm_xz = Vec2::new(
            sig.landmark.position.x as f32 + 0.5,
            sig.landmark.position.z as f32 + 0.5,
        );
        if lm_xz.distance(player_xz) <= 220.0 {
            let alpha = 0.45 + 0.45 * (sig.pulse_time * 3.5).sin().abs();
            let color = Color::srgba(1.0, 0.62, 0.16, alpha);
            gizmos.line(
                Vec3::new(lm_xz.x, sig.landmark.position.y as f32 - 4.0, lm_xz.y),
                Vec3::new(lm_xz.x, 110.0, lm_xz.y),
                color,
            );
        }
    }
}

/// Plugin registering exploration state, fog-of-war discovery, scanner, compass, and world map UI.
pub struct ExplorationPlugin;

impl Plugin for ExplorationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldMapState>()
            .init_resource::<ExplorationState>()
            .add_observer(on_regenerate_world)
            .add_observer(map_ui::on_map_button_activate)
            .add_systems(Startup, map_ui::setup_exploration_ui)
            .add_systems(Update, map_ui::toggle_world_map.in_set(GameSet::Input))
            .add_systems(Update, handle_scanner_input.in_set(GameSet::Gameplay))
            .add_systems(
                Update,
                (consume_exploration_dirty, update_exploration)
                    .chain()
                    .in_set(GameSet::WorldUpdate),
            )
            .add_systems(
                Update,
                draw_waypoint_beacon_gizmo.in_set(GameSet::Presentation),
            )
            .add_systems(
                Update,
                (
                    map_ui::handle_world_map_controls,
                    map_ui::update_map_button_visuals,
                    map_ui::update_map_textures,
                    map_ui::update_compass_bar,
                    map_ui::update_discovery_toast_and_sidebar,
                )
                    .chain()
                    .in_set(GameSet::UiSync),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::DefaultTerrainGenerator;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn relative_bearing_matches_cardinal_directions() {
        // Facing North (-Z) at yaw = 0:
        assert!(relative_bearing(0.0, Vec2::new(0.0, -10.0)).abs() < 0.001);
        assert!((relative_bearing(0.0, Vec2::new(10.0, 0.0)) - FRAC_PI_2).abs() < 0.001);
        assert!((relative_bearing(0.0, Vec2::new(-10.0, 0.0)) + FRAC_PI_2).abs() < 0.001);
        assert!((relative_bearing(0.0, Vec2::new(0.0, 10.0)).abs() - std::f32::consts::PI).abs() < 0.001);

        // Turned left by 90 deg (yaw = +PI/2) -> now facing West (-X):
        assert!(relative_bearing(FRAC_PI_2, Vec2::new(-10.0, 0.0)).abs() < 0.001);
        assert!((relative_bearing(FRAC_PI_2, Vec2::new(0.0, -10.0)) - FRAC_PI_2).abs() < 0.001);
    }

    #[test]
    fn reveal_around_populates_fog_of_war_cells() {
        let terrain_gen = DefaultTerrainGenerator::new(42, 12, 22.0, 0.011);
        let registry = BlockRegistry::default();
        let mut state = ExplorationState::default();

        let first = state.reveal_around(Vec2::new(8.0, 8.0), 4, &terrain_gen, &registry);
        assert!(first > 40 && first < 65);

        let second = state.reveal_around(Vec2::new(8.0, 8.0), 4, &terrain_gen, &registry);
        assert_eq!(second, 0, "already-revealed cells must not be re-added");
    }

    #[test]
    fn scanner_finds_nearest_undiscovered_and_skips_discovered() {
        let terrain_gen = DefaultTerrainGenerator::new(42, 12, 22.0, 0.011);
        let mut state = ExplorationState::default();

        let first = state
            .scan_nearest_undiscovered(Vec2::new(8.0, 8.0), &terrain_gen)
            .expect("seed must have undiscovered landmarks within scan range");
        state
            .discovered_landmarks
            .insert(first.region, first.clone());

        let second = state
            .scan_nearest_undiscovered(Vec2::new(8.0, 8.0), &terrain_gen)
            .expect("another undiscovered landmark must be found");
        assert_ne!(first.region, second.region);
    }
}
