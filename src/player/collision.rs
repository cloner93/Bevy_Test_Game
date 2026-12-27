//! Axis-aligned bounding box (AABB) voxel collision detection and axis-separated resolution.

use bevy::prelude::*;

use crate::blocks::BlockRegistry;
use crate::world::VoxelWorld;

/// Returns the world-space axis-aligned bounding box `(min, max)` for an entity at `center`.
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

/// Returns `true` if the AABB centered at `center` intersects any solid voxel in `world`.
pub fn collides_with_world(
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

/// Resolves penetration along a single axis (`0 = X`, `1 = Y`, `2 = Z`) against solid voxels.
#[allow(clippy::too_many_arguments)]
pub fn resolve_axis(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockId;
    use crate::world::ChunkData;

    #[test]
    fn falling_aabb_resolves_cleanly_onto_floor_block() {
        let registry = BlockRegistry::default();
        let mut world = VoxelWorld::default();
        let mut chunk = ChunkData::new_empty();
        chunk.set(4, 2, 4, BlockId::STONE);
        world.insert_chunk(IVec3::ZERO, chunk);

        let he = Vec3::new(0.3, 0.9, 0.3);
        let penetrating = Vec3::new(4.5, 3.5, 4.5); // bottom at 2.6, inside stone [2, 3]
        assert!(collides_with_world(&world, &registry, penetrating, he));

        let resolved_y = resolve_axis(penetrating.y, -5.0, he.y, 1, &world, &registry, penetrating, he);
        assert!(resolved_y >= 3.0 + he.y);
        assert!(!collides_with_world(
            &world,
            &registry,
            Vec3::new(4.5, resolved_y, 4.5),
            he
        ));
    }
}
