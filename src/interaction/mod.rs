//! Voxel raycasting (Amanatides & Woo DDA), block highlighting, and editing.

use bevy::prelude::*;

use crate::blocks::{BlockId, BlockRegistry};
use crate::core::{BlockChanged, CursorLockState, GameSet};
use crate::player::{
    Player, PlayerCamera, PlayerHotbar, PlayerSettings, block_overlaps_aabb, player_aabb,
};
use crate::world::VoxelWorld;

/// Maximum reach distance for breaking and placing blocks.
pub const MAX_REACH_DISTANCE: f32 = 6.5;

/// Result of a successful ray-voxel intersection.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct RaycastHit {
    /// Coordinates of the hit solid block.
    pub block_pos: IVec3,
    /// Coordinates of the empty block immediately adjacent to the hit face.
    pub adjacent_pos: IVec3,
    /// Outward unit normal of the hit face.
    pub face_normal: IVec3,
}

/// Currently targeted block under the player's crosshair.
#[derive(Resource, Default, Debug)]
pub struct TargetedBlock(pub Option<RaycastHit>);

/// Performs an exact 3D Amanatides & Woo DDA traversal against solid blocks.
pub fn raycast_voxel(
    world: &VoxelWorld,
    registry: &BlockRegistry,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<RaycastHit> {
    let dir = direction.normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }

    let mut voxel = origin.floor().as_ivec3();
    let step = IVec3::new(
        if dir.x > 0.0 {
            1
        } else if dir.x < 0.0 {
            -1
        } else {
            0
        },
        if dir.y > 0.0 {
            1
        } else if dir.y < 0.0 {
            -1
        } else {
            0
        },
        if dir.z > 0.0 {
            1
        } else if dir.z < 0.0 {
            -1
        } else {
            0
        },
    );

    let t_delta = Vec3::new(
        if step.x != 0 {
            (1.0 / dir.x).abs()
        } else {
            f32::INFINITY
        },
        if step.y != 0 {
            (1.0 / dir.y).abs()
        } else {
            f32::INFINITY
        },
        if step.z != 0 {
            (1.0 / dir.z).abs()
        } else {
            f32::INFINITY
        },
    );

    let mut t_max = Vec3::new(
        int_bound(origin.x, dir.x),
        int_bound(origin.y, dir.y),
        int_bound(origin.z, dir.z),
    );

    let mut last_normal = IVec3::ZERO;
    let mut traveled = 0.0;

    while traveled <= max_distance {
        let block = world.get_block(voxel);
        if registry.is_solid(block) {
            return Some(RaycastHit {
                block_pos: voxel,
                adjacent_pos: voxel + last_normal,
                face_normal: last_normal,
            });
        }

        if t_max.x < t_max.y {
            if t_max.x < t_max.z {
                traveled = t_max.x;
                t_max.x += t_delta.x;
                voxel.x += step.x;
                last_normal = IVec3::new(-step.x, 0, 0);
            } else {
                traveled = t_max.z;
                t_max.z += t_delta.z;
                voxel.z += step.z;
                last_normal = IVec3::new(0, 0, -step.z);
            }
        } else if t_max.y < t_max.z {
            traveled = t_max.y;
            t_max.y += t_delta.y;
            voxel.y += step.y;
            last_normal = IVec3::new(0, -step.y, 0);
        } else {
            traveled = t_max.z;
            t_max.z += t_delta.z;
            voxel.z += step.z;
            last_normal = IVec3::new(0, 0, -step.z);
        }
    }

    None
}

/// Distance along ray component `ds` from `s` to the next integer grid plane.
#[inline]
fn int_bound(s: f32, ds: f32) -> f32 {
    if ds > 0.0 {
        let frac = s - s.floor();
        (1.0 - frac) / ds
    } else if ds < 0.0 {
        let frac = s - s.floor();
        if frac == 0.0 {
            1.0 / -ds
        } else {
            frac / -ds
        }
    } else {
        f32::INFINITY
    }
}

fn update_targeted_block(
    world: Res<VoxelWorld>,
    registry: Res<BlockRegistry>,
    mut targeted: ResMut<TargetedBlock>,
    player_q: Query<&Player>,
    camera_q: Query<&GlobalTransform, With<PlayerCamera>>,
) {
    let Ok(cam_tf) = camera_q.single() else {
        targeted.0 = None;
        return;
    };
    let extra_reach = if player_q.single().is_ok_and(|p| p.third_person) {
        4.2
    } else {
        0.0
    };
    let origin = cam_tf.translation();
    let direction = *cam_tf.forward();
    targeted.0 = raycast_voxel(
        &world,
        &registry,
        origin,
        direction,
        MAX_REACH_DISTANCE + extra_reach,
    );
}

fn draw_target_highlight(targeted: Res<TargetedBlock>, mut gizmos: Gizmos) {
    let Some(hit) = targeted.0 else {
        return;
    };
    let center = hit.block_pos.as_vec3() + Vec3::splat(0.5);
    gizmos.cube(
        Transform::from_translation(center).with_scale(Vec3::splat(1.008)),
        Color::srgba(0.05, 0.05, 0.05, 0.9),
    );
}

fn handle_hotbar_selection(keys: Res<ButtonInput<KeyCode>>, mut player_q: Query<&mut Player>) {
    let Ok(mut player) = player_q.single_mut() else {
        return;
    };
    let bindings = [
        (KeyCode::Digit1, 0),
        (KeyCode::Digit2, 1),
        (KeyCode::Digit3, 2),
        (KeyCode::Digit4, 3),
        (KeyCode::Digit5, 4),
        (KeyCode::Digit6, 5),
        (KeyCode::Digit7, 6),
        (KeyCode::Digit8, 7),
        (KeyCode::Digit9, 8),
    ];
    for (key, slot) in bindings {
        if keys.just_pressed(key) {
            player.selected_slot = slot;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_block_editing(
    mouse: Res<ButtonInput<MouseButton>>,
    lock_state: Res<CursorLockState>,
    targeted: Res<TargetedBlock>,
    registry: Res<BlockRegistry>,
    hotbar: Res<PlayerHotbar>,
    settings: Res<PlayerSettings>,
    mut world: ResMut<VoxelWorld>,
    mut block_changed: MessageWriter<BlockChanged>,
    mut player_q: Query<(&mut Player, &Transform)>,
) {
    if !lock_state.locked || lock_state.just_locked {
        return;
    }
    let Some(hit) = targeted.0 else {
        return;
    };
    let Ok((mut player, player_tf)) = player_q.single_mut() else {
        return;
    };

    if mouse.just_pressed(MouseButton::Left) {
        let block = world.get_block(hit.block_pos);
        if registry.get(block).is_breakable && world.set_block(hit.block_pos, BlockId::AIR) {
            block_changed.write(BlockChanged {
                pos: hit.block_pos,
                old: block,
                new: BlockId::AIR,
            });
            player.swing_timer = 0.28;
        }
    } else if mouse.just_pressed(MouseButton::Right) && hit.face_normal != IVec3::ZERO {
        let target_pos = hit.adjacent_pos;
        let place_block = hotbar.get(player.selected_slot);

        // Prevent placing a solid block directly inside the player's own bounding box.
        if registry.is_solid(place_block) && !player.fly_mode {
            let (p_min, p_max) = player_aabb(player_tf.translation, settings.half_extents);
            if block_overlaps_aabb(target_pos, p_min, p_max) {
                return;
            }
        }

        let prev = world.get_block(target_pos);
        if world.set_block(target_pos, place_block) {
            block_changed.write(BlockChanged {
                pos: target_pos,
                old: prev,
                new: place_block,
            });
            player.swing_timer = 0.28;
        }
    }
}

/// Plugin handling raycast targeting, highlight gizmo, hotbar keys, and block edits.
pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TargetedBlock>()
            .add_systems(
                Update,
                (
                    handle_hotbar_selection,
                    update_targeted_block,
                    handle_block_editing,
                )
                    .chain()
                    .in_set(GameSet::Gameplay),
            )
            .add_systems(Update, draw_target_highlight.in_set(GameSet::Presentation));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::ChunkData;

    #[test]
    fn raycast_hits_expected_block_and_face() {
        let registry = BlockRegistry::default();
        let mut world = VoxelWorld::default();
        let mut chunk = ChunkData::new_empty();
        chunk.set(5, 3, 2, BlockId::STONE);
        world.insert_chunk(IVec3::ZERO, chunk);

        let origin = Vec3::new(5.5, 3.5, 7.5);
        let direction = Vec3::new(0.0, 0.0, -1.0);
        let hit = raycast_voxel(&world, &registry, origin, direction, 10.0)
            .expect("ray should hit stone block");

        assert_eq!(hit.block_pos, IVec3::new(5, 3, 2));
        assert_eq!(hit.adjacent_pos, IVec3::new(5, 3, 3));
        assert_eq!(hit.face_normal, IVec3::Z);
    }
}
