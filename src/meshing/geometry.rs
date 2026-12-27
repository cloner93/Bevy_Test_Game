//! Voxel face culling, 4-level vertex ambient occlusion, and shape geometry emitters.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::blocks::textures::{BlockTextureAtlas, TILE_GENERIC};
use crate::blocks::{BlockId, BlockRegistry, BlockShape};
use crate::meshing::ChunkNeighborhood;
use crate::world::CHUNK_SIZE;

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

#[derive(Default)]
struct MeshBuffers {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl MeshBuffers {
    fn into_mesh(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        Some(mesh)
    }
}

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

    let mut bufs = MeshBuffers::default();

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
                        emit_cross_plant(pos, def.top_tile, &mut bufs);
                        continue;
                    }
                    BlockShape::FlatLayer => {
                        emit_flat_layer(pos, def.top_tile, &mut bufs);
                        continue;
                    }
                    BlockShape::Lantern => {
                        emit_lantern(pos, def.top_tile, &mut bufs);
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

                    let base_vertex = bufs.positions.len() as u32;
                    let tile_idx = def.tile_for_normal(face.normal);
                    let tile_uvs = quad_uvs(tile_idx);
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

                        let ao_factor = match ao {
                            0 => 0.42,
                            1 => 0.62,
                            2 => 0.82,
                            _ => 1.00,
                        };
                        let shade = face.shade * ao_factor;

                        bufs.positions.push([
                            (pos.x + corner[0]) as f32,
                            (pos.y + corner[1]) as f32,
                            (pos.z + corner[2]) as f32,
                        ]);
                        bufs.normals.push(normal_f);
                        bufs.uvs.push(tile_uvs[i]);
                        bufs.colors.push([
                            base_color[0] * shade,
                            base_color[1] * shade,
                            base_color[2] * shade,
                            base_color[3],
                        ]);
                    }

                    // Flip quad diagonal when AO anisotropy warrants smoother interpolation.
                    if ao_levels[0] + ao_levels[2] > ao_levels[1] + ao_levels[3] {
                        bufs.indices.extend_from_slice(&[
                            base_vertex,
                            base_vertex + 1,
                            base_vertex + 2,
                            base_vertex,
                            base_vertex + 2,
                            base_vertex + 3,
                        ]);
                    } else {
                        bufs.indices.extend_from_slice(&[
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

    bufs.into_mesh()
}

#[inline]
fn quad_uvs(tile_idx: u16) -> [[f32; 2]; 4] {
    let (uv_min, uv_max) = BlockTextureAtlas::tile_uv_rect(tile_idx);
    [
        [uv_min[0], uv_max[1]],
        [uv_max[0], uv_max[1]],
        [uv_max[0], uv_min[1]],
        [uv_min[0], uv_min[1]],
    ]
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
        return false;
    }
    if !block_transparent
        && (registry.is_transparent(neighbor) || registry.get(neighbor).shape != BlockShape::Cube)
    {
        return true;
    }
    false
}

/// Emits 2 intersecting double-sided diagonal planes (`X`-shape) for flowers, grass, kelp & coral.
fn emit_cross_plant(pos: IVec3, tile_idx: u16, bufs: &mut MeshBuffers) {
    let tile_uvs = quad_uvs(tile_idx);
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
        let base = bufs.positions.len() as u32;
        for i in 0..4 {
            bufs.positions.push(verts[i]);
            bufs.normals.push(n);
            bufs.uvs.push(tile_uvs[i]);
            bufs.colors.push([shade, shade, shade, 1.0]);
        }
        bufs.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Emits a thin double-sided horizontal layer near the bottom of the cell (lily pads, mine rails).
fn emit_flat_layer(pos: IVec3, tile_idx: u16, bufs: &mut MeshBuffers) {
    let tile_uvs = quad_uvs(tile_idx);
    let p = pos.as_vec3();
    let y = p.y + 0.05;
    let verts = [
        [p.x, y, p.z + 1.0],
        [p.x + 1.0, y, p.z + 1.0],
        [p.x + 1.0, y, p.z],
        [p.x, y, p.z],
    ];

    let base = bufs.positions.len() as u32;
    for (i, v) in verts.into_iter().enumerate() {
        bufs.positions.push(v);
        bufs.normals.push([0.0, 1.0, 0.0]);
        bufs.uvs.push(tile_uvs[i]);
        bufs.colors.push([0.98, 0.98, 0.98, 1.0]);
    }
    bufs.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Emits a sculpted compact lantern box (`0.44 x 0.56 x 0.44`) centered in the voxel cell.
fn emit_lantern(pos: IVec3, tile_idx: u16, bufs: &mut MeshBuffers) {
    let tile_uvs = quad_uvs(tile_idx);
    let p = pos.as_vec3();
    let min = Vec3::new(p.x + 0.28, p.y + 0.02, p.z + 0.28);
    let max = Vec3::new(p.x + 0.72, p.y + 0.60, p.z + 0.72);

    for face in &FACES {
        let base = bufs.positions.len() as u32;
        let nf = [
            face.normal.x as f32,
            face.normal.y as f32,
            face.normal.z as f32,
        ];
        for (i, c) in face.corners.iter().enumerate() {
            bufs.positions.push([
                if c[0] == 0 { min.x } else { max.x },
                if c[1] == 0 { min.y } else { max.y },
                if c[2] == 0 { min.z } else { max.z },
            ]);
            bufs.normals.push(nf);
            bufs.uvs.push(tile_uvs[i]);
            bufs.colors.push([1.05, 1.05, 1.0, 1.0]);
        }
        bufs.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::world::ChunkData;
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
        assert_eq!(mesh.count_vertices(), 16);
        assert_eq!(mesh.indices().expect("indexed mesh").len(), 24);
    }
}
