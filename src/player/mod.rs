//! First-person player controller, cursor locking, and AABB voxel collision.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::blocks::BlockRegistry;
use crate::world::{VoxelWorld, world_to_chunk_pos};
use crate::worldgen::{DefaultTerrainGenerator, WorldGenConfig};

/// Tracks whether the mouse cursor is currently captured for FPS look.
#[derive(Resource, Default, Debug)]
pub struct CursorLockState {
    pub locked: bool,
    /// True only on the frame the cursor transitioned from unlocked to locked,
    /// preventing the click-to-capture from also breaking a block.
    pub just_locked: bool,
}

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
    pub fly_mode: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub selected_slot: usize,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            grounded: false,
            fly_mode: false,
            yaw: 0.0,
            pitch: -0.25,
            selected_slot: 0,
        }
    }
}

/// Marker component attached to the first-person camera child entity.
#[derive(Component, Debug)]
pub struct PlayerCamera;

/// Returns the world-space axis-aligned bounding box `(min, max)` for a player at `center`.
#[inline]
pub fn player_aabb(center: Vec3, half_extents: Vec3) -> (Vec3, Vec3) {
    (center - half_extents, center + half_extents)
}

/// Returns `true` if the block cube `[block_pos, block_pos + 1]` overlaps `(aabb_min, aabb_max)`.
#[inline]
pub fn block_overlaps_aabb(block_pos: IVec3, aabb_min: Vec3, aabb_max: Vec3) -> bool {
    let b_min = block_pos.as_vec3();
    let b_max = b_min + Vec3::ONE;
    aabb_min.x < b_max.x
        && aabb_max.x > b_min.x
        && aabb_min.y < b_max.y
        && aabb_max.y > b_min.y
        && aabb_min.z < b_max.z
        && aabb_max.z > b_min.z
}

fn spawn_player(
    mut commands: Commands,
    settings: Res<PlayerSettings>,
    gen_config: Res<WorldGenConfig>,
) {
    // Compute the starting terrain surface so the player spawns safely above ground.
    let generator = DefaultTerrainGenerator::from_config(&gen_config);
    let spawn_x = 8;
    let spawn_z = 8;
    let surface_y = generator.surface_height(spawn_x, spawn_z).max(gen_config.sea_level);
    let spawn_y = surface_y as f32 + 1.0 + settings.half_extents.y + 1.5;

    let player = Player::default();
    let yaw_quat = Quat::from_rotation_y(player.yaw);
    let pitch_quat = Quat::from_rotation_x(player.pitch);

    commands
        .spawn((
            player,
            Transform::from_xyz(spawn_x as f32 + 0.5, spawn_y, spawn_z as f32 + 0.5)
                .with_rotation(yaw_quat),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                PlayerCamera,
                Camera3d::default(),
                Transform::from_xyz(0.0, settings.eye_offset_y, 0.0).with_rotation(pitch_quat),
            ));
        });
}

fn manage_cursor_lock(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    panel_state: Option<Res<crate::settings_panel::SettingsPanelState>>,
    mut lock_state: ResMut<CursorLockState>,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    lock_state.just_locked = false;
    let Ok(mut cursor) = cursor_q.single_mut() else {
        return;
    };

    let panel_open = panel_state.is_some_and(|s| s.open);

    if keys.just_pressed(KeyCode::Escape) && lock_state.locked {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
        lock_state.locked = false;
    } else if mouse.just_pressed(MouseButton::Left) && !lock_state.locked && !panel_open {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
        lock_state.locked = true;
        lock_state.just_locked = true;
    }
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

fn player_movement_and_collision(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<PlayerSettings>,
    world: Res<VoxelWorld>,
    registry: Res<BlockRegistry>,
    mut player_q: Query<(&mut Player, &mut Transform)>,
) {
    let Ok((mut player, mut tf)) = player_q.single_mut() else {
        return;
    };

    if keys.just_pressed(KeyCode::KeyF) {
        player.fly_mode = !player.fly_mode;
        player.velocity = Vec3::ZERO;
        player.grounded = false;
    }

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

    let sprint = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        settings.sprint_multiplier
    } else {
        1.0
    };
    let target_speed = settings.walk_speed * sprint;
    player.velocity.x = wish.x * target_speed;
    player.velocity.z = wish.z * target_speed;

    if keys.pressed(KeyCode::Space) && player.grounded {
        player.velocity.y = settings.jump_speed;
        player.grounded = false;
    }

    player.velocity.y = (player.velocity.y - settings.gravity * dt).max(-45.0);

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

fn collides_with_world(
    world: &VoxelWorld,
    registry: &BlockRegistry,
    center: Vec3,
    half_extents: Vec3,
) -> bool {
    let epsilon = 0.0005;
    let min = (center - half_extents + Vec3::splat(epsilon))
        .floor()
        .as_ivec3();
    let max = (center + half_extents - Vec3::splat(epsilon))
        .floor()
        .as_ivec3();

    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                if registry.is_solid(world.get_block(IVec3::new(x, y, z))) {
                    return true;
                }
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn resolve_axis(
    coord: f32,
    velocity: f32,
    half_extent: f32,
    axis: usize,
    world: &VoxelWorld,
    registry: &BlockRegistry,
    center: Vec3,
    half_extents: Vec3,
) -> f32 {
    let epsilon = 0.0005;
    let min = (center - half_extents + Vec3::splat(epsilon))
        .floor()
        .as_ivec3();
    let max = (center + half_extents - Vec3::splat(epsilon))
        .floor()
        .as_ivec3();

    let mut resolved = coord;
    for y in min.y..=max.y {
        for z in min.z..=max.z {
            for x in min.x..=max.x {
                if !registry.is_solid(world.get_block(IVec3::new(x, y, z))) {
                    continue;
                }
                let block_coord = match axis {
                    0 => x as f32,
                    1 => y as f32,
                    _ => z as f32,
                };
                if velocity > 0.0 {
                    resolved = resolved.min(block_coord - half_extent - epsilon);
                } else if velocity < 0.0 {
                    resolved = resolved.max(block_coord + 1.0 + half_extent + epsilon);
                }
            }
        }
    }
    resolved
}

/// Plugin handling player spawning, cursor lock, mouse look, and collision physics.
pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorLockState>()
            .init_resource::<PlayerSettings>()
            .add_systems(Startup, spawn_player)
            .add_systems(
                Update,
                (manage_cursor_lock, player_look, player_movement_and_collision).chain(),
            );
    }
}
