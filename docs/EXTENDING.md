# Extending the Game

This guide shows concrete patterns for expanding **Bevy Voxel Game** while preserving its clean plugin boundaries.

## 1. Adding a New Block Type

Open `src/blocks/mod.rs`:

1. Add a new constant on `BlockId`:
   ```rust
   pub const SNOW: BlockId = BlockId(9);
   ```
2. Register its metadata inside `BlockRegistry::register_defaults` (or dynamically from a startup system/config file):
   ```rust
   self.register(BlockDefinition {
       id: BlockId::SNOW,
       name: "Snow",
       is_solid: true,
       is_transparent: false,
       is_breakable: true,
       top_color: srgb_rgba(0.95, 0.97, 1.0, 1.0),
       side_color: srgb_rgba(0.90, 0.93, 0.98, 1.0),
       bottom_color: srgb_rgba(0.84, 0.88, 0.94, 1.0),
   });
   ```
3. Optionally add `BlockId::SNOW` to `HOTBAR_BLOCKS` so it can be placed directly.

> **Tip:** To load blocks from JSON/RON/TOML later, add `serde` and replace `register_defaults` with a loader that populates `BlockRegistry` before `WorldGenPlugin` starts spawning tasks.

---

## 2. Writing a Custom Terrain Generator (Biomes / Caves / Flat World)

Implement the `TerrainGenerator` trait in `src/worldgen/mod.rs` (or a new submodule like `src/worldgen/biomes.rs`):

```rust
use bevy::prelude::*;
use bevy_voxel_game::blocks::BlockId;
use bevy_voxel_game::world::{CHUNK_SIZE, CHUNK_SIZE_I32, ChunkData};
use bevy_voxel_game::worldgen::TerrainGenerator;

pub struct FlatWorldGenerator {
    pub ground_y: i32,
}

impl TerrainGenerator for FlatWorldGenerator {
    fn generate_chunk(&self, chunk_pos: IVec3) -> ChunkData {
        let mut chunk = ChunkData::new_empty();
        let origin_y = chunk_pos.y * CHUNK_SIZE_I32;

        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                for ly in 0..CHUNK_SIZE {
                    let wy = origin_y + ly as i32;
                    if wy == 0 {
                        chunk.set(lx, ly, lz, BlockId::BEDROCK);
                    } else if wy < self.ground_y {
                        chunk.set(lx, ly, lz, BlockId::DIRT);
                    } else if wy == self.ground_y {
                        chunk.set(lx, ly, lz, BlockId::GRASS);
                    }
                }
            }
        }
        chunk
    }
}
```

Then replace `ActiveGenerator` during app setup:

```rust
app.insert_resource(ActiveGenerator(Arc::new(FlatWorldGenerator { ground_y: 8 })));
```

For **3D caves**, sample a 3D Perlin/Simplex noise function inside the `(lx, ly, lz)` loop and carve voxels to `BlockId::AIR` when `cave_noise > threshold`.

For **biomes**, add separate low-frequency `temperature` and `humidity` 2D noise layers to choose between Plains, Desert, Forest, and Mountains.

---

## 3. Upgrading to Texture Atlas or Texture Array

Right now `meshing/mod.rs` assigns `[0..1]` UVs and vertex colors (`ATTRIBUTE_COLOR`) to every quad. To switch to pixel-art textures:

1. Pack all block face sprites into a single `Image` atlas (e.g., `256×256` with `16×16` tiles) and configure `ImageSampler::nearest()` for crisp voxel pixels.
2. Add `tile_top`, `tile_side`, and `tile_bottom` indices (or UV rects) to `BlockDefinition`.
3. In `build_chunk_mesh`, remap `FACE_UVS` into the block's tile UV rectangle (adding a tiny half-texel inset to prevent bleeding).
4. Set `base_color_texture: Some(atlas_handle)` on `VoxelMaterial` and keep multiplying vertex colors by the AO/directional shade factor!

---

## 4. Upgrading to Greedy Meshing

When increasing `render_distance` (e.g., `12+`), greedy meshing dramatically cuts triangle count on flat terrain:

1. For each of the 3 axes and 2 face directions (`±X, ±Y, ±Z`), sweep through all 16 slices.
2. Build a `16×16` mask storing `(BlockId, ao_signature)` for every exposed face on that slice.
3. Expand maximal rectangles of identical `(BlockId, ao_signature)` values and emit a single merged quad per rectangle.
4. Keep `build_chunk_mesh` as the single entry point so the async worker pipeline stays unchanged.

> Note: With a texture atlas, greedy meshing requires either a texture array (`texture_2d_array`) or tiled UVs via a custom WGSL/WESL shader.

---

## 5. Adding Separate Translucent Water Rendering

To render truly see-through water without breaking opaque depth sorting:

1. Split `build_chunk_mesh` output into `struct ChunkMeshes { opaque: Option<Mesh>, translucent: Option<Mesh> }`.
2. Create a second shared material `WaterMaterial` with `alpha_mode: AlphaMode::Blend` and slight specular reflectivity.
3. Spawn opaque and translucent meshes as sibling or child entities per chunk.

---

## 6. Adding Persistence (`src/storage/`)

Because `VoxelWorld` is strictly decoupled from rendering:

1. Create a `src/storage/mod.rs` plugin storing modified chunk coordinates (`HashSet<IVec3>`).
2. Add a serialization crate (e.g., `serde` + `bincode` or `postcard`) plus Run-Length Encoding (RLE) over `ChunkData::as_slice()`.
3. Before `stream_chunks_around_player` generates a chunk from noise, check if a saved chunk exists on disk and load it instead.
4. When unloading a modified chunk, serialize it asynchronously on `AsyncComputeTaskPool`.

---

## 7. Preparing for Multiplayer

Because `VoxelWorld`, `blocks`, and `worldgen` have no rendering dependencies:

- Move `blocks`, `world`, and `worldgen` into a shared workspace crate (`voxel_core`).
- Run a headless Bevy `MinimalPlugins` server that owns the authoritative `VoxelWorld` and validates block edits.
- Have clients send edit intents and render chunk deltas streamed over UDP/QUIC (e.g., `bevy_renet` or `lightyear`).
