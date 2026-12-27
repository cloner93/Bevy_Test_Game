//! Asynchronous voxel meshing with face culling and per-vertex ambient occlusion.
//!
//! Each dirty chunk snapshots its `3x3x3` neighborhood via cheap `Arc` clones
//! and builds its mesh on [`AsyncComputeTaskPool`] so the main render thread
//! never stalls during exploration or block edits.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use futures_lite::future::{block_on, poll_once};

use crate::blocks::textures::{BlockTextureAtlas, TILE_GENERIC};
use crate::blocks::{BlockId, BlockRegistry, BlockShape};
use crate::world::{
    CHUNK_SIZE, CHUNK_SIZE_I32, ChunkData, VoxelWorld, chunk_to_world_origin, world_to_chunk_pos,
};

/// Maximum number of dirty chunk meshes dispatched to worker threads per frame.
const MAX_MESH_TASKS_PER_FRAME: usize = 8;

/// Marker component attached to every rendered chunk mesh entity.
#[derive(Component, Copy, Clone, Debug)]
pub struct ChunkMeshMarker(pub IVec3);

/// Shared vertex-colored PBR material used across all chunk meshes.
///
/// Sharing a single material allows every chunk to render in one draw call.
#[derive(Resource, Clone)]
pub struct VoxelMaterial(pub Handle<StandardMaterial>);

/// Lightweight `3x3x3` neighborhood snapshot for seamless cross-chunk culling & AO.
#[derive(Clone)]
pub struct ChunkNeighborhood {
    center_pos: IVec3,
    /// Indexed as `(dx + 1) + (dy + 1) * 3 + (dz + 1) * 9`.
    chunks: [Option<Arc<ChunkData>>; 27],
}

impl ChunkNeighborhood {
    /// Captures O(1) `Arc` clones of `center_pos` and its 26 surrounding chunks.
    pub fn from_world(world: &VoxelWorld, center_pos: IVec3) -> Option<Self> {
        if !world.has_chunk(center_pos) {
            return None;
        }
        let mut chunks: [Option<Arc<ChunkData>>; 27] = std::array::from_fn(|_| None);
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let idx = Self::slot_index(dx, dy, dz);
                    chunks[idx] = world.get_chunk_arc(center_pos + IVec3::new(dx, dy, dz));
                }
            }
        }
        Some(Self { center_pos, chunks })
    }

    /// Creates a neighborhood containing only a single isolated chunk (handy for tests).
    pub fn single(center_pos: IVec3, chunk: Arc<ChunkData>) -> Self {
        let mut chunks: [Option<Arc<ChunkData>>; 27] = std::array::from_fn(|_| None);
        chunks[Self::slot_index(0, 0, 0)] = Some(chunk);
        Self { center_pos, chunks }
    }

    #[inline]
    fn slot_index(dx: i32, dy: i32, dz: i32) -> usize {
        ((dx + 1) + (dy + 1) * 3 + (dz + 1) * 9) as usize
    }

    #[inline]
    pub fn center_chunk(&self) -> Option<&ChunkData> {
        self.chunks[Self::slot_index(0, 0, 0)].as_deref()
    }

    /// Reads a block at coordinates relative to the center chunk origin (`[-16, 31]`).
    #[inline]
    pub fn get_local(&self, x: i32, y: i32, z: i32) -> BlockId {
        let cx = x.div_euclid(CHUNK_SIZE_I32);
        let cy = y.div_euclid(CHUNK_SIZE_I32);
        let cz = z.div_euclid(CHUNK_SIZE_I32);
        if !(-1..=1).contains(&cx) || !(-1..=1).contains(&cy) || !(-1..=1).contains(&cz) {
            return BlockId::AIR;
        }
        let Some(chunk) = self.chunks[Self::slot_index(cx, cy, cz)].as_deref() else {
            return BlockId::AIR;
        };
        let lx = x.rem_euclid(CHUNK_SIZE_I32) as usize;
        let ly = y.rem_euclid(CHUNK_SIZE_I32) as usize;
        let lz = z.rem_euclid(CHUNK_SIZE_I32) as usize;
        chunk.get(lx, ly, lz)
    }

    #[inline]
    pub fn center_pos(&self) -> IVec3 {
        self.center_pos
    }
}

/// Geometry descriptor for one face of a unit voxel cube.
struct FaceDef {
    normal: IVec3,
    /// Four corners in counter-clockwise (CCW) order when viewed from outside.
    corners: [[i32; 3]; 4],
    /// Subtle directional shading multiplier for visual depth separation.
    shade: f32,
}

const FACES: [FaceDef; 6] = [
    // +X (East)
    FaceDef {
        normal: IVec3::X,
        corners: [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]],
        shade: 0.82,
    },
    // -X (West)
    FaceDef {
        normal: IVec3::NEG_X,
        corners: [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
        shade: 0.80,
    },
    // +Y (Top)
    FaceDef {
        normal: IVec3::Y,
        corners: [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]],
        shade: 1.00,
    },
    // -Y (Bottom)
    FaceDef {
        normal: IVec3::NEG_Y,
        corners: [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
        shade: 0.62,
    },
    // +Z (South)
    FaceDef {
        normal: IVec3::Z,
        corners: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
        shade: 0.90,
    },
    // -Z (North)
    FaceDef {
        normal: IVec3::NEG_Z,
        corners: [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]],
        shade: 0.86,
    },
];

/// Builds a culled, vertex-AO shaded Bevy [`Mesh`] for `chunk_pos`.
///
/// Returns `None` if the chunk is empty or has no exposed faces.
pub fn build_chunk_mesh(
    _chunk_pos: IVec3,
    neighborhood: &ChunkNeighborhood,
    registry: &BlockRegistry,
) -> Option<Mesh> {
    let center = neighborhood.center_chunk()?;
    if center.is_empty() {
        return None;
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for y in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let block = center.get(x, y, z);
                if block == BlockId::AIR {
                    continue;
                }
                let def = registry.get(block);
                let pos = IVec3::new(x as i32, y as i32, z as i32);

                match def.shape {
                    BlockShape::CrossPlant => {
                        emit_cross_plant(
                            pos,
                            def.top_tile,
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                        );
                        continue;
                    }
                    BlockShape::FlatLayer => {
                        emit_flat_layer(
                            pos,
                            def.top_tile,
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                        );
                        continue;
                    }
                    BlockShape::Lantern => {
                        emit_lantern(
                            pos,
                            def.top_tile,
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                        );
                        continue;
                    }
                    BlockShape::Cube => {}
                }

                for face in &FACES {
                    let n_pos = pos + face.normal;
                    let neighbor = neighborhood.get_local(n_pos.x, n_pos.y, n_pos.z);

                    if !should_emit_face(block, def.is_transparent, neighbor, registry) {
                        continue;
                    }

                    let base_vertex = positions.len() as u32;
                    let tile_idx = def.tile_for_normal(face.normal);
                    let (uv_min, uv_max) = BlockTextureAtlas::tile_uv_rect(tile_idx);
                    let tile_uvs = [
                        [uv_min[0], uv_max[1]],
                        [uv_max[0], uv_max[1]],
                        [uv_max[0], uv_min[1]],
                        [uv_min[0], uv_min[1]],
                    ];
                    let base_color = if tile_idx == TILE_GENERIC {
                        def.color_for_normal(face.normal)
                    } else {
                        [1.0, 1.0, 1.0, def.color_for_normal(face.normal)[3]]
                    };
                    let normal_f = [
                        face.normal.x as f32,
                        face.normal.y as f32,
                        face.normal.z as f32,
                    ];

                    let mut ao_levels = [3u8; 4];

                    for (i, corner) in face.corners.iter().enumerate() {
                        let ao = if def.is_transparent {
                            3
                        } else {
                            compute_vertex_ao(neighborhood, registry, pos, face.normal, *corner)
                        };
                        ao_levels[i] = ao;

                        // Convert AO level [0..=3] to a smooth brightness multiplier.
                        let ao_factor = match ao {
                            0 => 0.42,
                            1 => 0.62,
                            2 => 0.82,
                            _ => 1.00,
                        };
                        let shade = face.shade * ao_factor;

                        positions.push([
                            (pos.x + corner[0]) as f32,
                            (pos.y + corner[1]) as f32,
                            (pos.z + corner[2]) as f32,
                        ]);
                        normals.push(normal_f);
                        uvs.push(tile_uvs[i]);
                        colors.push([
                            base_color[0] * shade,
                            base_color[1] * shade,
                            base_color[2] * shade,
                            base_color[3],
                        ]);
                    }

                    // Flip quad diagonal when AO anisotropy warrants smoother interpolation.
                    if ao_levels[0] + ao_levels[2] > ao_levels[1] + ao_levels[3] {
                        indices.extend_from_slice(&[
                            base_vertex,
                            base_vertex + 1,
                            base_vertex + 2,
                            base_vertex,
                            base_vertex + 2,
                            base_vertex + 3,
                        ]);
                    } else {
                        indices.extend_from_slice(&[
                            base_vertex + 1,
                            base_vertex + 2,
                            base_vertex + 3,
                            base_vertex + 1,
                            base_vertex + 3,
                            base_vertex,
                        ]);
                    }
                }
            }
        }
    }

    if indices.is_empty() {
        return None;
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    Some(mesh)
}

/// Face culling rule between a source block and its neighbor along a face normal.
#[inline]
fn should_emit_face(
    block: BlockId,
    block_transparent: bool,
    neighbor: BlockId,
    registry: &BlockRegistry,
) -> bool {
    if neighbor == BlockId::AIR {
        return true;
    }
    if neighbor == block {
        // Hide interior faces between identical blocks (e.g., water-water, leaves-leaves).
        return false;
    }
    if !block_transparent && (registry.is_transparent(neighbor) || registry.get(neighbor).shape != BlockShape::Cube) {
        return true;
    }
    false
}

/// Emits 2 intersecting double-sided diagonal planes (`X`-shape) for flowers, grass, kelp & coral.
#[allow(clippy::too_many_arguments)]
fn emit_cross_plant(
    pos: IVec3,
    tile_idx: u16,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[f32; 4]>,
    indices: &mut Vec<u32>,
) {
    let (uv_min, uv_max) = BlockTextureAtlas::tile_uv_rect(tile_idx);
    let tile_uvs = [
        [uv_min[0], uv_max[1]],
        [uv_max[0], uv_max[1]],
        [uv_max[0], uv_min[1]],
        [uv_min[0], uv_min[1]],
    ];
    let p = pos.as_vec3();
    let inset = 0.14;
    let a = [p.x + inset, p.y, p.z + inset];
    let b = [p.x + 1.0 - inset, p.y, p.z + 1.0 - inset];
    let c = [p.x + 1.0 - inset, p.y + 0.94, p.z + 1.0 - inset];
    let d = [p.x + inset, p.y + 0.94, p.z + inset];

    let e = [p.x + 1.0 - inset, p.y, p.z + inset];
    let f = [p.x + inset, p.y, p.z + 1.0 - inset];
    let g = [p.x + inset, p.y + 0.94, p.z + 1.0 - inset];
    let h = [p.x + 1.0 - inset, p.y + 0.94, p.z + inset];

    let quads = [
        ([a, b, c, d], [0.0, 1.0, 0.0], 0.96_f32),
        ([b, a, d, c], [0.0, 1.0, 0.0], 0.92_f32),
        ([e, f, g, h], [0.0, 1.0, 0.0], 0.94_f32),
        ([f, e, h, g], [0.0, 1.0, 0.0], 0.90_f32),
    ];

    for (verts, n, shade) in quads {
        let base = positions.len() as u32;
        for i in 0..4 {
            positions.push(verts[i]);
            normals.push(n);
            uvs.push(tile_uvs[i]);
            colors.push([shade, shade, shade, 1.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Emits a thin double-sided horizontal layer near the bottom of the cell (lily pads, mine rails).
#[allow(clippy::too_many_arguments)]
fn emit_flat_layer(
    pos: IVec3,
    tile_idx: u16,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[f32; 4]>,
    indices: &mut Vec<u32>,
) {
    let (uv_min, uv_max) = BlockTextureAtlas::tile_uv_rect(tile_idx);
    let tile_uvs = [
        [uv_min[0], uv_max[1]],
        [uv_max[0], uv_max[1]],
        [uv_max[0], uv_min[1]],
        [uv_min[0], uv_min[1]],
    ];
    let p = pos.as_vec3();
    let y = p.y + 0.05;
    let v0 = [p.x, y, p.z + 1.0];
    let v1 = [p.x + 1.0, y, p.z + 1.0];
    let v2 = [p.x + 1.0, y, p.z];
    let v3 = [p.x, y, p.z];

    let base = positions.len() as u32;
    for (i, v) in [v0, v1, v2, v3].into_iter().enumerate() {
        positions.push(v);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push(tile_uvs[i]);
        colors.push([0.98, 0.98, 0.98, 1.0]);
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Emits a sculpted compact lantern box (`0.44 x 0.56 x 0.44`) centered in the voxel cell.
#[allow(clippy::too_many_arguments)]
fn emit_lantern(
    pos: IVec3,
    tile_idx: u16,
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[f32; 4]>,
    indices: &mut Vec<u32>,
) {
    let (uv_min, uv_max) = BlockTextureAtlas::tile_uv_rect(tile_idx);
    let tile_uvs = [
        [uv_min[0], uv_max[1]],
        [uv_max[0], uv_max[1]],
        [uv_max[0], uv_min[1]],
        [uv_min[0], uv_min[1]],
    ];
    let p = pos.as_vec3();
    let min = Vec3::new(p.x + 0.28, p.y + 0.02, p.z + 0.28);
    let max = Vec3::new(p.x + 0.72, p.y + 0.60, p.z + 0.72);

    for face in &FACES {
        let base = positions.len() as u32;
        let nf = [face.normal.x as f32, face.normal.y as f32, face.normal.z as f32];
        for (i, c) in face.corners.iter().enumerate() {
            positions.push([
                if c[0] == 0 { min.x } else { max.x },
                if c[1] == 0 { min.y } else { max.y },
                if c[2] == 0 { min.z } else { max.z },
            ]);
            normals.push(nf);
            uvs.push(tile_uvs[i]);
            colors.push([1.05, 1.05, 1.0, 1.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Minecraft-style 4-level ambient occlusion (`0` darkest corner .. `3` open).
fn compute_vertex_ao(
    neighborhood: &ChunkNeighborhood,
    registry: &BlockRegistry,
    block_pos: IVec3,
    normal: IVec3,
    corner: [i32; 3],
) -> u8 {
    let base = block_pos + normal;
    let step_x = if normal.x == 0 {
        if corner[0] == 1 { 1 } else { -1 }
    } else {
        0
    };
    let step_y = if normal.y == 0 {
        if corner[1] == 1 { 1 } else { -1 }
    } else {
        0
    };
    let step_z = if normal.z == 0 {
        if corner[2] == 1 { 1 } else { -1 }
    } else {
        0
    };

    let mut tangent_steps = [IVec3::ZERO; 2];
    let mut count = 0;
    if step_x != 0 {
        tangent_steps[count] = IVec3::new(step_x, 0, 0);
        count += 1;
    }
    if step_y != 0 {
        tangent_steps[count] = IVec3::new(0, step_y, 0);
        count += 1;
    }
    if step_z != 0 {
        tangent_steps[count] = IVec3::new(0, 0, step_z);
    }

    let s1_pos = base + tangent_steps[0];
    let s2_pos = base + tangent_steps[1];
    let c_pos = base + tangent_steps[0] + tangent_steps[1];

    let s1 = registry.occludes_ao(neighborhood.get_local(s1_pos.x, s1_pos.y, s1_pos.z)) as u8;
    let s2 = registry.occludes_ao(neighborhood.get_local(s2_pos.x, s2_pos.y, s2_pos.z)) as u8;
    let c = registry.occludes_ao(neighborhood.get_local(c_pos.x, c_pos.y, c_pos.z)) as u8;

    if s1 == 1 && s2 == 1 {
        0
    } else {
        3 - (s1 + s2 + c)
    }
}

/// Resource tracking in-flight background mesh compilation tasks.
#[derive(Resource, Default)]
pub struct PendingMeshTasks {
    tasks: HashMap<IVec3, Task<Option<Mesh>>>,
}

impl PendingMeshTasks {
    /// Cancels and drops all in-flight mesh build tasks.
    pub fn clear(&mut self) {
        self.tasks.clear();
    }
}

fn setup_voxel_material(
    mut commands: Commands,
    atlas: Res<BlockTextureAtlas>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let handle = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(atlas.atlas_handle.clone()),
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 0.88,
        reflectance: 0.14,
        ..default()
    });
    commands.insert_resource(VoxelMaterial(handle));
}

fn dispatch_mesh_tasks(
    mut world: ResMut<VoxelWorld>,
    registry: Res<BlockRegistry>,
    mut pending: ResMut<PendingMeshTasks>,
    viewer_q: Query<&GlobalTransform, With<crate::player::Player>>,
) {
    let center = viewer_q
        .single()
        .map(|tf| world_to_chunk_pos(tf.translation().floor().as_ivec3()))
        .unwrap_or(IVec3::ZERO);

    let batch = world.pop_closest_dirty_chunks(center, MAX_MESH_TASKS_PER_FRAME);
    if batch.is_empty() {
        return;
    }

    let pool = AsyncComputeTaskPool::get();
    for chunk_pos in batch {
        let Some(neighborhood) = ChunkNeighborhood::from_world(&world, chunk_pos) else {
            continue;
        };
        let reg = registry.clone();
        let task = pool.spawn(async move { build_chunk_mesh(chunk_pos, &neighborhood, &reg) });
        // Replacing an older task cancels stale geometry if the player edited rapidly.
        pending.tasks.insert(chunk_pos, task);
    }
}

fn apply_finished_meshes(
    mut commands: Commands,
    mut world: ResMut<VoxelWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<VoxelMaterial>,
    mut pending: ResMut<PendingMeshTasks>,
    mut mesh_q: Query<&mut Mesh3d, With<ChunkMeshMarker>>,
) {
    let mut finished = Vec::new();
    pending.tasks.retain(|&pos, task| {
        if let Some(mesh_opt) = block_on(poll_once(task)) {
            finished.push((pos, mesh_opt));
            false
        } else {
            true
        }
    });

    for (pos, mesh_opt) in finished {
        if !world.has_chunk(pos) {
            continue;
        }

        match mesh_opt {
            Some(mesh) => {
                let handle = meshes.add(mesh);
                if let Some(entity) = world.get_chunk_entity(pos)
                    && let Ok(mut mesh_comp) = mesh_q.get_mut(entity)
                {
                    mesh_comp.0 = handle;
                    continue;
                }
                let entity = commands
                    .spawn((
                        ChunkMeshMarker(pos),
                        Mesh3d(handle),
                        MeshMaterial3d(material.0.clone()),
                        Transform::from_translation(chunk_to_world_origin(pos)),
                    ))
                    .id();
                world.set_chunk_entity(pos, entity);
            }
            None => {
                if let Some(entity) = world.remove_chunk_entity(pos) {
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}

/// Plugin managing voxel material setup and asynchronous chunk meshing.
pub struct MeshingPlugin;

impl Plugin for MeshingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingMeshTasks>()
            .add_systems(Startup, setup_voxel_material)
            .add_systems(Update, (dispatch_mesh_tasks, apply_finished_meshes).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn empty_chunk_produces_no_mesh() {
        let registry = BlockRegistry::default();
        let chunk = Arc::new(ChunkData::new_empty());
        let neighborhood = ChunkNeighborhood::single(IVec3::ZERO, chunk);
        assert!(build_chunk_mesh(IVec3::ZERO, &neighborhood, &registry).is_none());
    }

    #[test]
    fn single_block_has_six_faces_and_valid_winding() {
        let registry = BlockRegistry::default();
        let mut data = ChunkData::new_empty();
        data.set(4, 4, 4, BlockId::STONE);
        let neighborhood = ChunkNeighborhood::single(IVec3::ZERO, Arc::new(data));

        let mesh = build_chunk_mesh(IVec3::ZERO, &neighborhood, &registry)
            .expect("single solid block must emit a mesh");
        assert_eq!(mesh.count_vertices(), 24);
        assert_eq!(mesh.indices().expect("indexed mesh").len(), 36);

        let VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("expected Float32x3 positions");
        };
        let VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!("expected Float32x3 normals");
        };
        let Indices::U32(indices) = mesh.indices().unwrap() else {
            panic!("expected U32 indices");
        };

        for tri in indices.as_chunks::<3>().0 {
            let v0 = Vec3::from(positions[tri[0] as usize]);
            let v1 = Vec3::from(positions[tri[1] as usize]);
            let v2 = Vec3::from(positions[tri[2] as usize]);
            let n = Vec3::from(normals[tri[0] as usize]);
            let geo_normal = (v1 - v0).cross(v2 - v0);
            assert!(
                geo_normal.dot(n) > 0.0,
                "triangle winding inverted for normal {n:?}"
            );
        }
    }

    #[test]
    fn adjacent_solid_blocks_cull_shared_face() {
        let registry = BlockRegistry::default();
        let mut data = ChunkData::new_empty();
        data.set(4, 4, 4, BlockId::STONE);
        data.set(5, 4, 4, BlockId::DIRT);
        let neighborhood = ChunkNeighborhood::single(IVec3::ZERO, Arc::new(data));

        let mesh = build_chunk_mesh(IVec3::ZERO, &neighborhood, &registry)
            .expect("two adjacent blocks must emit a mesh");
        // 12 total faces minus 2 culled shared faces = 10 faces.
        assert_eq!(mesh.count_vertices(), 40);
        assert_eq!(mesh.indices().expect("indexed mesh").len(), 60);
    }

    #[test]
    fn cross_plant_emits_x_shaped_quads_not_cube() {
        let registry = BlockRegistry::default();
        let mut data = ChunkData::new_empty();
        data.set(4, 4, 4, BlockId::RED_FLOWER);
        let neighborhood = ChunkNeighborhood::single(IVec3::ZERO, Arc::new(data));

        let mesh = build_chunk_mesh(IVec3::ZERO, &neighborhood, &registry)
            .expect("cross-plant flower must emit an X-shaped mesh");
        // 4 double-sided diagonal quads = 16 vertices, 24 indices (not a 24-vertex cube).
        assert_eq!(mesh.count_vertices(), 16);
        assert_eq!(mesh.indices().expect("indexed mesh").len(), 24);
    }
}
