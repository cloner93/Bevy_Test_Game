# Architecture Guide

This document explains the technical design of **Bevy Voxel Game**, how its plugins interact, and why key data-structure decisions were made for future scalability.

## High-Level Plugin Architecture

Every subsystem is implemented as an independent Bevy `Plugin` wired together in `src/main.rs`:

```mermaid
flowchart LR
    Blocks["BlocksPlugin<br/>(BlockRegistry)"]
    World["WorldPlugin<br/>(VoxelWorld + Arc&lt;ChunkData&gt;)"]
    WorldGen["WorldGenPlugin<br/>(Async Generation &amp; Streaming)"]
    Meshing["MeshingPlugin<br/>(Async Face Culling &amp; AO)"]
    Player["PlayerPlugin<br/>(Input, Camera &amp; AABB Physics)"]
    Interaction["InteractionPlugin<br/>(DDA Raycast &amp; Block Edits)"]
    Settings["SettingsPanelPlugin<br/>(Live World, Physics &amp; Lighting)"]
    UI["UiPlugin<br/>(Crosshair, HUD &amp; Hotbar)"]

    Blocks --> Meshing
    Blocks --> Player
    Blocks --> Interaction
    Blocks --> UI

    WorldGen -->|"insert_chunk / remove_chunk"| World
    Interaction -->|"set_block (marks dirty)"| World
    Settings -->|"Regenerate / clear chunks"| World
    Settings -->|"Update config &amp; generator"| WorldGen
    Settings -->|"Tune physics &amp; unlock cursor"| Player
    Settings -->|"Cancel stale mesh tasks"| Meshing
    World -->|"Arc snapshots of 3x3x3"| Meshing
    World -->|"is_solid queries"| Player
    World -->|"raycast queries"| Interaction
    Player -->|"Transform &amp; CursorLockState"| WorldGen
    Player -->|"Transform &amp; CursorLockState"| Interaction
    Player -->|"State &amp; selected_slot"| UI
```

## Core Design Principles

### 1. Decoupled World Data (`src/world/`)
- `VoxelWorld` holds pure voxel state (`HashMap<IVec3, Arc<ChunkData>>`) with **zero** dependency on rendering meshes, textures, or Bevy lighting.
- Each `ChunkData` stores a flat heap-allocated `Box<[BlockId; 4096]>` (`16 × 16 × 16`), costing exactly **8 KiB** per chunk plus a `u16` `non_air_count` for instant empty-chunk checks.
- Index layout is `x + z * 16 + y * 256` (`X` fastest, then `Z`, then `Y`), keeping horizontal slices cache-friendly during terrain generation and meshing.
- Wrapping chunks in `Arc<ChunkData>` allows:
  - **O(1) snapshots** when spawning background meshing tasks (incrementing refcounts instead of cloning 8 KiB × 27 buffers).
  - **Copy-on-Write (`Arc::make_mut`)** when a player edits a block: if a worker thread currently reads the old chunk snapshot, Rust transparently clones only that single edited chunk with zero locks or race conditions.

### 2. Euclidean Coordinate Mapping (`src/world/chunk.rs`)
Standard integer division (`/`) and remainder (`%`) round toward zero and misbehave on negative coordinates. All coordinate conversions use `div_euclid` and `rem_euclid`:

| World Coord | Chunk Coord | Local Coord |
| ---: | ---: | ---: |
| `0` | `0` | `0` |
| `15` | `0` | `15` |
| `-1` | `-1` | `15` |
| `-16` | `-1` | `0` |
| `-17` | `-2` | `15` |

### 3. Asynchronous Terrain Generation & Streaming (`src/worldgen/mod.rs`)
- `stream_chunks_around_player` computes the player's current chunk, unloads chunks beyond `render_distance + 2`, sorts missing chunks closest-first, and spawns up to `max_concurrent_tasks` jobs on Bevy's `AsyncComputeTaskPool`.
- `poll_generated_chunks` checks finished tasks using `futures_lite::future::{block_on, poll_once}` (non-blocking) and inserts them into `VoxelWorld`.
- The `TerrainGenerator` trait is stored as `Arc<dyn TerrainGenerator>`, allowing future generators (biomes, caves, structures, flat worlds) to be swapped in without modifying streaming code.

### 4. Seamless Cross-Chunk Meshing & Vertex AO (`src/meshing/mod.rs`)
- Whenever a chunk is inserted or a block changes, `VoxelWorld` marks the owning chunk dirty. If the edited voxel sits on a boundary (`0` or `15`), `VoxelWorld` also marks adjacent cardinal and diagonal chunks dirty so face culling and AO stay seam-free.
- `ChunkNeighborhood` captures the center chunk and its 26 surrounding chunks (`3×3×3` array of `Option<Arc<ChunkData>>`).
- `build_chunk_mesh` runs on `AsyncComputeTaskPool`:
  - **Face Culling**: Emits faces against `AIR` or from opaque blocks against transparent blocks (`WATER`, `LEAVES`). Identical neighboring blocks (`WATER`–`WATER`, `LEAVES`–`LEAVES`) cull internal faces.
  - **CCW Winding**: Every face quad defines its 4 vertices counter-clockwise when viewed from outside so `(v1 - v0) × (v2 - v0)` points along the outward face normal (verified by unit tests).
  - **4-Level Vertex Ambient Occlusion**: Samples the two side neighbors and one diagonal corner in the tangent plane at `pos + normal`. If both sides occlude (`s1 == 1 && s2 == 1`), AO is `0`; otherwise `3 - (s1 + s2 + c)`.
  - **Diagonal Flipping**: Flips the quad split diagonal when `ao[0] + ao[2] <= ao[1] + ao[3]` to prevent anisotropic shading artifacts.
  - **Single Draw Call per Chunk**: All faces share a single `StandardMaterial` driven by vertex colors (`Mesh::ATTRIBUTE_COLOR`).

### 5. Player Physics & Collision (`src/player/mod.rs`)
- Uses Bevy 0.17+ / 0.20 window APIs: `CursorOptions` as a standalone component on the `PrimaryWindow` entity and `AccumulatedMouseMotion` for crisp mouse look deltas.
- `CursorLockState::just_locked` ensures the left click that captures the cursor does not immediately break the block under the crosshair on the same frame.
- Movement freezes gravity while the chunk underneath the player's feet is still generating, preventing falling into the void at startup or during rapid teleports.
- Walk collision resolves the player's AABB one axis at a time (`X → Y → Z`), accurately detecting `grounded` on negative-Y collisions.

### 6. Voxel Raycasting (`src/interaction/mod.rs`)
- `raycast_voxel` implements the 3D **Amanatides & Woo DDA** grid traversal algorithm. It visits every voxel along the camera forward ray in exact order with zero tunneling and returns:
  - `block_pos`: hit solid block
  - `adjacent_pos`: empty placement neighbor
  - `face_normal`: outward unit normal of the hit face
- Right-click placement checks `block_overlaps_aabb` against the player's bounding box in walk mode so players cannot trap themselves inside solid blocks.

### 7. Live Settings Panel (`src/settings_panel/mod.rs`)
- Pure native Bevy 0.20 UI panel toggled with `Tab` (`Display::None` when closed so hidden buttons never capture input).
- Opening unlocks the cursor and signals `PlayerPlugin::manage_cursor_lock` not to recapture on button clicks.
- Clicking **Regenerate World** cancels pending generation/meshing tasks, clears loaded chunks via `VoxelWorld::clear_all_chunks()`, installs a fresh `ActiveGenerator`, and repositions the player safely above the new surface.
- Adjusting `Sun Angle` rotates the `SunLight` directional light and smoothly interpolates `ClearColor` across night, sunset, and day.

## Unit Test Coverage

| Module | Test | What It Guarantees |
| :--- | :--- | :--- |
| `world::chunk` | `negative_coordinate_mapping_is_euclidean` | Exact mapping for zero, positive, and negative voxel coordinates |
| `world::chunk` | `chunk_data_tracks_non_air_count` | Accurate `non_air_count` and `is_empty()` transitions |
| `world` | `set_block_marks_boundary_neighbors_dirty` | Boundary edits trigger neighbor remeshing |
| `world` | `clear_all_chunks_resets_world_and_returns_entities` | World reset clears chunks/dirty flags and returns entity handles |
| `worldgen` | `generator_from_config_respects_height_scale` | Terrain elevation spread scales with `terrain_height_scale` |
| `meshing` | `empty_chunk_produces_no_mesh` | Empty chunks produce no GPU mesh |
| `meshing` | `single_block_has_six_faces_and_valid_winding` | 24 verts, 36 indices, and outward CCW normals on every triangle |
| `meshing` | `adjacent_solid_blocks_cull_shared_face` | Adjacent opaque blocks cull their shared face (40 verts, 60 indices) |
| `interaction` | `raycast_hits_expected_block_and_face` | DDA hits expected block coordinates, adjacent slot, and face normal |
| `settings_panel` | `sky_color_is_darker_at_night_than_day` | Sky luminance responds properly to sun elevation |
| `settings_panel` | `default_lighting_settings_match_expected_baseline` | Valid positive sun baseline and shadows enabled |
