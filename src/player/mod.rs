//! First-person / third-person player controller, articulated avatar, swimming, and AABB collision.

pub mod avatar;
pub mod collision;
pub mod inventory;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;

use crate::blocks::{BlockId, BlockRegistry};
use crate::core::{ActiveModal, CursorLockState, GameSet, RegenerateWorld, TeleportPlayer};
use crate::world::{VoxelWorld, world_to_chunk_pos};
use crate::worldgen::{ActiveGenerator, TerrainGenerator, WorldGenConfig};
pub use collision::{block_overlaps_aabb, collides_with_world, player_aabb, resolve_axis};
pub use inventory::{HOTBAR_BLOCKS, PlayerHotbar};

/// Tuning parameters for player movement and collision geometry.
#[derive(Resource, Clone, Debug)]
pub struct PlayerSettings {
    pub walk_speed: f32,
    pub sprint_multiplier: f32,
    pub fly_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub mouse_sensitivity: f32,
    /// Half-extents of the player's axis-aligned bounding box centered at `Transform`.
    pub half_extents: Vec3,
    /// Vertical offset of the first-person camera relative to the player body center.
    pub eye_offset_y: f32,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            walk_speed: 6.0,
            sprint_multiplier: 1.6,
            fly_speed: 14.0,
            jump_speed: 8.2,
            gravity: 24.0,
            mouse_sensitivity: 0.0022,
            half_extents: Vec3::new(0.3, 0.9, 0.3),
            eye_offset_y: 0.65,
        }
    }
}

/// Core player state component attached to the player body entity.
#[derive(Component, Debug)]
pub struct Player {
    pub velocity: Vec3,
    pub grounded: bool,
    pub in_water: bool,
    pub fly_mode: bool,
    pub third_person: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub selected_slot: usize,
    pub walk_cycle: f32,
    pub swing_timer: f32,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            grounded: false,
            in_water: false,
            fly_mode: false,
            third_person: false,
            yaw: 0.0,
            pitch: -0.25,
            selected_slot: 0,
            walk_cycle: 0.0,
            swing_timer: 0.0,
        }
    }
}

/// Marker component attached to the first-person camera child entity.
#[derive(Component, Debug)]
pub struct PlayerCamera;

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

fn on_teleport_player(
    trigger: On<TeleportPlayer>,
    terrain_gen: Res<ActiveGenerator>,
    gen_config: Res<WorldGenConfig>,
    settings: Res<PlayerSettings>,
    mut player_q: Query<(&mut Player, &mut Transform)>,
) {
    if let Ok((mut player, mut tf)) = player_q.single_mut() {
        teleport_player_safely(
            trigger.target_xz,
            terrain_gen.0.as_ref(),
            gen_config.sea_level,
            settings.half_extents.y,
            &mut player,
            &mut tf,
        );
    }
}

fn on_regenerate_world_reposition(
    _trigger: On<RegenerateWorld>,
    gen_config: Res<WorldGenConfig>,
    settings: Res<PlayerSettings>,
    mut player_q: Query<(&mut Player, &mut Transform)>,
) {
    let new_gen = crate::worldgen::DefaultTerrainGenerator::from_config(&gen_config);
    if let Ok((mut player, mut tf)) = player_q.single_mut() {
        let px = tf.translation.x.floor() as i32;
        let pz = tf.translation.z.floor() as i32;
        let surface_y = new_gen.surface_height(px, pz).max(gen_config.sea_level);
        let safe_y = surface_y as f32 + 1.0 + settings.half_extents.y + 1.5;
        if tf.translation.y < safe_y || !player.fly_mode {
            tf.translation.y = safe_y;
        }
        player.velocity = Vec3::ZERO;
        player.grounded = false;
    }
}

fn spawn_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    settings: Res<PlayerSettings>,
    gen_config: Res<WorldGenConfig>,
    terrain_gen: Res<ActiveGenerator>,
) {
    // Find a dry, non-ocean spawn point above sea level using the active generator.
    let spawn_col = terrain_gen.0.find_safe_spawn();
    let spawn_y = spawn_col.y as f32 + settings.half_extents.y + 1.5;
    let view_dist = gen_config.render_distance as f32 * 16.0;

    let player = Player::default();
    let yaw_quat = Quat::from_rotation_y(player.yaw);
    let pitch_quat = Quat::from_rotation_x(player.pitch);

    let player_entity = commands
        .spawn((
            player,
            Transform::from_xyz(spawn_col.x as f32 + 0.5, spawn_y, spawn_col.z as f32 + 0.5)
                .with_rotation(yaw_quat),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                PlayerCamera,
                Camera3d::default(),
                DistanceFog {
                    color: Color::srgb(0.56, 0.78, 0.96),
                    directional_light_color: Color::srgba(1.0, 0.95, 0.85, 0.35),
                    directional_light_exponent: 24.0,
                    falloff: FogFalloff::Linear {
                        start: view_dist * 0.58,
                        end: view_dist * 0.96,
                    },
                },
                Transform::from_xyz(0.0, settings.eye_offset_y, 0.0).with_rotation(pitch_quat),
            ));
        })
        .id();

    avatar::spawn_player_avatar(&mut commands, &mut meshes, &mut materials, player_entity);
}

fn player_look(
    lock_state: Res<CursorLockState>,
    motion: Res<AccumulatedMouseMotion>,
    settings: Res<PlayerSettings>,
    mut player_q: Query<(&mut Player, &mut Transform), Without<PlayerCamera>>,
    mut camera_q: Query<&mut Transform, With<PlayerCamera>>,
) {
    if !lock_state.locked || motion.delta == Vec2::ZERO {
        return;
    }
    let Ok((mut player, mut player_tf)) = player_q.single_mut() else {
        return;
    };
    let Ok(mut cam_tf) = camera_q.single_mut() else {
        return;
    };

    let pitch_limit = 89.0_f32.to_radians();
    player.yaw -= motion.delta.x * settings.mouse_sensitivity;
    player.pitch = (player.pitch - motion.delta.y * settings.mouse_sensitivity)
        .clamp(-pitch_limit, pitch_limit);

    player_tf.rotation = Quat::from_rotation_y(player.yaw);
    cam_tf.rotation = Quat::from_rotation_x(player.pitch);
}

fn handle_player_mode_toggles(
    keys: Res<ButtonInput<KeyCode>>,
    modal: Res<ActiveModal>,
    mut player_q: Query<&mut Player>,
) {
    if modal.any_open() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyF)
        && let Ok(mut player) = player_q.single_mut()
    {
        player.fly_mode = !player.fly_mode;
        player.velocity = Vec3::ZERO;
        player.grounded = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn player_movement_and_collision(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<PlayerSettings>,
    world: Res<VoxelWorld>,
    registry: Res<BlockRegistry>,
    modal: Res<ActiveModal>,
    mut player_q: Query<(&mut Player, &mut Transform)>,
) {
    if modal.any_open() {
        return;
    }
    let Ok((mut player, mut tf)) = player_q.single_mut() else {
        return;
    };

    let dt = time.delta_secs().min(0.05);
    let forward = Vec3::new(-player.yaw.sin(), 0.0, -player.yaw.cos());
    let right = Vec3::new(player.yaw.cos(), 0.0, -player.yaw.sin());

    let mut wish = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        wish += forward;
    }
    if keys.pressed(KeyCode::KeyS) {
        wish -= forward;
    }
    if keys.pressed(KeyCode::KeyD) {
        wish += right;
    }
    if keys.pressed(KeyCode::KeyA) {
        wish -= right;
    }
    if wish.length_squared() > 0.0 {
        wish = wish.normalize();
    }

    if player.fly_mode {
        let mut vertical = 0.0;
        if keys.pressed(KeyCode::Space) {
            vertical += 1.0;
        }
        if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ShiftLeft) {
            vertical -= 1.0;
        }
        let speed = settings.fly_speed;
        let move_vec = (wish + Vec3::Y * vertical).clamp_length_max(1.0) * speed;
        tf.translation += move_vec * dt;
        player.velocity = move_vec;
        return;
    }

    // Avoid falling into the void before initial chunks around the player finish generating.
    let feet_world = (tf.translation - Vec3::new(0.0, settings.half_extents.y + 0.1, 0.0))
        .floor()
        .as_ivec3();
    if !world.has_chunk(world_to_chunk_pos(feet_world)) {
        player.velocity = Vec3::ZERO;
        return;
    }

    // Check if the player is swimming in water for natural buoyancy.
    let body_block = world.get_block(tf.translation.floor().as_ivec3());
    let feet_block = world.get_block(feet_world);
    player.in_water = body_block == BlockId::WATER || feet_block == BlockId::WATER;

    let sprint = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        settings.sprint_multiplier
    } else {
        1.0
    };
    let water_drag = if player.in_water { 0.62 } else { 1.0 };
    let target_speed = settings.walk_speed * sprint * water_drag;
    player.velocity.x = wish.x * target_speed;
    player.velocity.z = wish.z * target_speed;

    if player.in_water {
        if keys.pressed(KeyCode::Space) {
            player.velocity.y = 4.6;
        } else {
            player.velocity.y = (player.velocity.y - settings.gravity * 0.22 * dt).max(-3.2);
        }
    } else {
        if keys.pressed(KeyCode::Space) && player.grounded {
            player.velocity.y = settings.jump_speed;
            player.grounded = false;
        }
        player.velocity.y = (player.velocity.y - settings.gravity * dt).max(-45.0);
    }

    // Axis-separated AABB resolution: X -> Y -> Z.
    let he = settings.half_extents;
    let mut pos = tf.translation;

    pos.x += player.velocity.x * dt;
    if collides_with_world(&world, &registry, pos, he) {
        pos.x = resolve_axis(pos.x, player.velocity.x, he.x, 0, &world, &registry, pos, he);
        player.velocity.x = 0.0;
    }

    let vel_y = player.velocity.y;
    pos.y += vel_y * dt;
    player.grounded = false;
    if collides_with_world(&world, &registry, pos, he) {
        pos.y = resolve_axis(pos.y, vel_y, he.y, 1, &world, &registry, pos, he);
        if vel_y < 0.0 {
            player.grounded = true;
        }
        player.velocity.y = 0.0;
    }

    pos.z += player.velocity.z * dt;
    if collides_with_world(&world, &registry, pos, he) {
        pos.z = resolve_axis(pos.z, player.velocity.z, he.z, 2, &world, &registry, pos, he);
        player.velocity.z = 0.0;
    }

    tf.translation = pos;
}

/// Plugin handling player spawning, hotbar, mouse look, collision physics, and avatar.
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerSettings>()
            .init_resource::<PlayerHotbar>()
            .add_observer(on_teleport_player)
            .add_observer(on_regenerate_world_reposition)
            .add_systems(Startup, spawn_player)
            .add_systems(
                Update,
                (player_look, handle_player_mode_toggles)
                    .chain()
                    .in_set(GameSet::Gameplay),
            )
            .add_systems(FixedUpdate, player_movement_and_collision)
            .add_systems(
                Update,
                avatar::update_player_avatar_and_camera.in_set(GameSet::Presentation),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::DefaultTerrainGenerator;

    #[test]
    fn teleport_player_safely_places_player_above_terrain() {
        let terrain_gen = DefaultTerrainGenerator::new(42, 12, 22.0, 0.011);
        let mut player = Player::default();
        let mut tf = Transform::default();
        teleport_player_safely(
            Vec2::new(120.0, -80.0),
            &terrain_gen,
            12,
            0.9,
            &mut player,
            &mut tf,
        );
        let expected_floor = terrain_gen.surface_height(120, -80).max(12) as f32;
        assert!(tf.translation.y > expected_floor + 1.0);
    }
}
