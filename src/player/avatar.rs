//! Articulated 3D voxel player avatar, full-body directional shadows, limb animation, and 1st/3rd-person camera.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

use crate::blocks::BlockRegistry;
use crate::player::{Player, PlayerCamera, PlayerSettings};
use crate::world::VoxelWorld;

#[derive(Component)]
pub(super) struct AvatarRoot;

#[derive(Component)]
pub(super) struct AvatarHead;

/// Marker placed on all avatar mesh parts so they switch to shadow-only layer 1 in 1st-person view.
#[derive(Component)]
pub(super) struct AvatarMeshPart;

#[derive(Component)]
pub(super) struct AvatarArmLeft;

#[derive(Component)]
pub(super) struct AvatarArmRight;

#[derive(Component)]
pub(super) struct AvatarLegLeft;

#[derive(Component)]
pub(super) struct AvatarLegRight;

/// Spawns the articulated explorer character hierarchy as a child of `player_entity`.
pub(super) fn spawn_player_avatar(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    player_entity: Entity,
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let mut mat = |r: f32, g: f32, b: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 0.85,
            ..default()
        })
    };

    let skin = mat(0.88, 0.72, 0.58);
    let hair = mat(0.24, 0.17, 0.12);
    let eye = mat(0.10, 0.12, 0.16);
    let jacket = mat(0.20, 0.44, 0.58);
    let backpack = mat(0.52, 0.34, 0.18);
    let belt = mat(0.22, 0.16, 0.12);
    let pants = mat(0.24, 0.28, 0.36);
    let boots = mat(0.16, 0.14, 0.12);

    commands.entity(player_entity).with_children(|player| {
        player
            .spawn((AvatarRoot, Transform::default(), Visibility::default()))
            .with_children(|body| {
                // Head + hair + eyes (all avatar parts start on shadow-only layer 1 in 1st-person
                // so looking straight down never clips into the chest while ground shadows stay full-body).
                body.spawn((
                    AvatarHead,
                    Transform::from_xyz(0.0, 0.64, 0.0),
                    Visibility::default(),
                ))
                .with_children(|head| {
                    head.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(skin.clone()),
                        Transform::from_scale(Vec3::new(0.40, 0.40, 0.40)),
                    ));
                    head.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(hair.clone()),
                        Transform::from_xyz(0.0, 0.15, 0.02).with_scale(Vec3::new(0.43, 0.16, 0.43)),
                    ));
                    head.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(eye.clone()),
                        Transform::from_xyz(-0.09, 0.02, -0.20).with_scale(Vec3::new(0.06, 0.06, 0.03)),
                    ));
                    head.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(eye.clone()),
                        Transform::from_xyz(0.09, 0.02, -0.20).with_scale(Vec3::new(0.06, 0.06, 0.03)),
                    ));
                });

                // Torso jacket + belt + explorer backpack.
                body.spawn((
                    AvatarMeshPart,
                    RenderLayers::layer(1),
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(jacket.clone()),
                    Transform::from_xyz(0.0, 0.12, 0.0).with_scale(Vec3::new(0.44, 0.62, 0.24)),
                ));
                body.spawn((
                    AvatarMeshPart,
                    RenderLayers::layer(1),
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(belt),
                    Transform::from_xyz(0.0, -0.15, 0.0).with_scale(Vec3::new(0.46, 0.09, 0.26)),
                ));
                body.spawn((
                    AvatarMeshPart,
                    RenderLayers::layer(1),
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(backpack),
                    Transform::from_xyz(0.0, 0.14, 0.19).with_scale(Vec3::new(0.34, 0.44, 0.16)),
                ));

                // Articulated Left Arm (pivot at shoulder y = 0.36).
                body.spawn((
                    AvatarArmLeft,
                    Transform::from_xyz(-0.30, 0.36, 0.0),
                    Visibility::default(),
                ))
                .with_children(|arm| {
                    arm.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(jacket.clone()),
                        Transform::from_xyz(0.0, -0.18, 0.0).with_scale(Vec3::new(0.15, 0.36, 0.16)),
                    ));
                    arm.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(skin.clone()),
                        Transform::from_xyz(0.0, -0.44, 0.0).with_scale(Vec3::new(0.13, 0.18, 0.14)),
                    ));
                });

                // Articulated Right Arm (swings on block break/place!).
                body.spawn((
                    AvatarArmRight,
                    Transform::from_xyz(0.30, 0.36, 0.0),
                    Visibility::default(),
                ))
                .with_children(|arm| {
                    arm.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(jacket),
                        Transform::from_xyz(0.0, -0.18, 0.0).with_scale(Vec3::new(0.15, 0.36, 0.16)),
                    ));
                    arm.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(skin),
                        Transform::from_xyz(0.0, -0.44, 0.0).with_scale(Vec3::new(0.13, 0.18, 0.14)),
                    ));
                });

                // Articulated Left Leg (pivot at hip y = -0.20, boot bottom flush at y = -0.90).
                body.spawn((
                    AvatarLegLeft,
                    Transform::from_xyz(-0.12, -0.20, 0.0),
                    Visibility::default(),
                ))
                .with_children(|leg| {
                    leg.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(pants.clone()),
                        Transform::from_xyz(0.0, -0.27, 0.0).with_scale(Vec3::new(0.18, 0.54, 0.20)),
                    ));
                    leg.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(boots.clone()),
                        Transform::from_xyz(0.0, -0.62, -0.03).with_scale(Vec3::new(0.19, 0.16, 0.24)),
                    ));
                });

                // Articulated Right Leg (pivot at hip y = -0.20, boot bottom flush at y = -0.90).
                body.spawn((
                    AvatarLegRight,
                    Transform::from_xyz(0.12, -0.20, 0.0),
                    Visibility::default(),
                ))
                .with_children(|leg| {
                    leg.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(pants),
                        Transform::from_xyz(0.0, -0.27, 0.0).with_scale(Vec3::new(0.18, 0.54, 0.20)),
                    ));
                    leg.spawn((
                        AvatarMeshPart,
                        RenderLayers::layer(1),
                        Mesh3d(cube),
                        MeshMaterial3d(boots),
                        Transform::from_xyz(0.0, -0.62, -0.03).with_scale(Vec3::new(0.19, 0.16, 0.24)),
                    ));
                });
            });
    });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_player_avatar_and_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<PlayerSettings>,
    world: Res<VoxelWorld>,
    registry: Res<BlockRegistry>,
    mut player_q: Query<(&mut Player, &Transform), Without<PlayerCamera>>,
    mut cam_q: Query<
        &mut Transform,
        (
            With<PlayerCamera>,
            Without<Player>,
            Without<AvatarRoot>,
            Without<AvatarHead>,
            Without<AvatarArmLeft>,
            Without<AvatarArmRight>,
            Without<AvatarLegLeft>,
            Without<AvatarLegRight>,
        ),
    >,
    mut avatar_root_q: Query<
        &mut Transform,
        (
            With<AvatarRoot>,
            Without<Player>,
            Without<PlayerCamera>,
            Without<AvatarHead>,
            Without<AvatarArmLeft>,
            Without<AvatarArmRight>,
            Without<AvatarLegLeft>,
            Without<AvatarLegRight>,
        ),
    >,
    mut head_q: Query<
        &mut Transform,
        (
            With<AvatarHead>,
            Without<Player>,
            Without<PlayerCamera>,
            Without<AvatarRoot>,
            Without<AvatarArmLeft>,
            Without<AvatarArmRight>,
            Without<AvatarLegLeft>,
            Without<AvatarLegRight>,
        ),
    >,
    mut avatar_mesh_q: Query<&mut RenderLayers, With<AvatarMeshPart>>,
    mut arm_l_q: Query<
        &mut Transform,
        (
            With<AvatarArmLeft>,
            Without<Player>,
            Without<PlayerCamera>,
            Without<AvatarRoot>,
            Without<AvatarHead>,
            Without<AvatarArmRight>,
            Without<AvatarLegLeft>,
            Without<AvatarLegRight>,
        ),
    >,
    mut arm_r_q: Query<
        &mut Transform,
        (
            With<AvatarArmRight>,
            Without<Player>,
            Without<PlayerCamera>,
            Without<AvatarRoot>,
            Without<AvatarHead>,
            Without<AvatarArmLeft>,
            Without<AvatarLegLeft>,
            Without<AvatarLegRight>,
        ),
    >,
    mut leg_l_q: Query<
        &mut Transform,
        (
            With<AvatarLegLeft>,
            Without<Player>,
            Without<PlayerCamera>,
            Without<AvatarRoot>,
            Without<AvatarHead>,
            Without<AvatarArmLeft>,
            Without<AvatarArmRight>,
            Without<AvatarLegRight>,
        ),
    >,
    mut leg_r_q: Query<
        &mut Transform,
        (
            With<AvatarLegRight>,
            Without<Player>,
            Without<PlayerCamera>,
            Without<AvatarRoot>,
            Without<AvatarHead>,
            Without<AvatarArmLeft>,
            Without<AvatarArmRight>,
            Without<AvatarLegLeft>,
        ),
    >,
) {
    let Ok((mut player, player_tf)) = player_q.single_mut() else {
        return;
    };

    if keys.just_pressed(KeyCode::KeyV) {
        player.third_person = !player.third_person;
    }

    let dt = time.delta_secs().min(0.05);
    let horiz_speed = Vec2::new(player.velocity.x, player.velocity.z).length();
    if horiz_speed > 0.25 && (player.grounded || player.in_water) {
        player.walk_cycle += dt * (horiz_speed * 1.65);
    } else {
        // Gently return stride to neutral stance.
        player.walk_cycle *= (1.0 - dt * 8.0).max(0.0);
    }
    if player.swing_timer > 0.0 {
        player.swing_timer = (player.swing_timer - dt).max(0.0);
    }

    let stride = (horiz_speed / settings.walk_speed.max(1.0)).clamp(0.0, 1.4);
    let swing_phase = player.walk_cycle.sin() * stride;
    let action_swing = if player.swing_timer > 0.0 {
        ((player.swing_timer / 0.28) * std::f32::consts::PI).sin() * 1.15
    } else {
        0.0
    };

    // Keep avatar centered at z = 0.0 so the ground shadow always aligns with the player's true feet.
    if let Ok(mut root_tf) = avatar_root_q.single_mut() {
        root_tf.translation.z = 0.0;
        root_tf.translation.y = if player.fly_mode {
            (time.elapsed_secs() * 2.4).sin() * 0.06
        } else {
            0.0
        };
    }

    // Head pitch tracking + render layer toggle:
    // layer 0 in 3rd-person (fully visible + shadows), layer 1 in 1st-person (shadow-only, clear view down).
    if let Ok(mut head_tf) = head_q.single_mut() {
        head_tf.rotation = Quat::from_rotation_x(player.pitch * 0.75);
    }
    let target_layer = if player.third_person {
        RenderLayers::layer(0)
    } else {
        RenderLayers::layer(1)
    };
    for mut layer in &mut avatar_mesh_q {
        if *layer != target_layer {
            *layer = target_layer.clone();
        }
    }

    // Limb animations (walking, sprinting, swimming, flying, and block break/place swing).
    let leg_angle = if player.fly_mode {
        0.22
    } else if !player.grounded && !player.in_water {
        0.35
    } else {
        swing_phase * 0.65
    };
    if let Ok(mut l_leg) = leg_l_q.single_mut() {
        l_leg.rotation = Quat::from_rotation_x(leg_angle);
    }
    if let Ok(mut r_leg) = leg_r_q.single_mut() {
        r_leg.rotation = Quat::from_rotation_x(-leg_angle);
    }
    if let Ok(mut l_arm) = arm_l_q.single_mut() {
        l_arm.rotation = Quat::from_rotation_x(-swing_phase * 0.58);
    }
    if let Ok(mut r_arm) = arm_r_q.single_mut() {
        r_arm.rotation = Quat::from_rotation_x(swing_phase * 0.58 + action_swing);
    }

    // Camera placement: smooth 1st-person head-bob or collision-clamped 3rd-person over-shoulder.
    if let Ok(mut cam_tf) = cam_q.single_mut() {
        if player.third_person {
            let desired_dist = 4.2_f32;
            let eye_local = Vec3::new(0.0, settings.eye_offset_y + 0.35, 0.0);
            let look_rot = Quat::from_rotation_x(player.pitch);
            let back_local = look_rot * Vec3::Z;

            // Step along camera ray in world space so 3rd-person camera never clips inside solid terrain.
            let eye_world = player_tf.translation + eye_local;
            let back_world = player_tf.rotation * back_local;
            let mut safe_dist = desired_dist;
            let steps = 16;
            for i in 1..=steps {
                let d = desired_dist * (i as f32 / steps as f32);
                let sample = (eye_world + back_world * d).floor().as_ivec3();
                if registry.is_solid(world.get_block(sample)) {
                    safe_dist = (d - 0.35).max(0.6);
                    break;
                }
            }

            cam_tf.translation = eye_local + back_local * safe_dist;
            cam_tf.rotation = look_rot;
        } else {
            let bob_y = if player.grounded && horiz_speed > 0.4 {
                (player.walk_cycle * 2.0).sin() * 0.045 * stride.min(1.0)
            } else {
                0.0
            };
            cam_tf.translation = Vec3::new(0.0, settings.eye_offset_y + bob_y, 0.0);
            cam_tf.rotation = Quat::from_rotation_x(player.pitch);
        }
    }
}
