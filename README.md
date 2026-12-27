# Bevy Voxel Game

A modular, extensible Minecraft-like voxel sandbox built with **Rust** and **Bevy 0.20**.

The codebase is organized as independent Bevy plugins so future features—such as biomes, greedy meshing, texture atlases, chunk persistence, and multiplayer—can be added without rewriting the core data model.

## Features Implemented

- **Data-Driven Block Registry (`blocks`)**: Compact `u16` `BlockId` identifiers and metadata (`is_solid`, `is_transparent`, `is_breakable`, directional face tints) stored in a global `BlockRegistry` resource.
- **Chunk-Based Voxel World (`world`)**: Flat `16×16×16` chunks wrapped in `Arc<ChunkData>` for O(1) copy-on-write snapshots across threads, Euclidean coordinate math for negative coordinates, and automatic neighbor dirty-marking on boundary edits.
- **Procedural World Generation & Streaming (`worldgen`)**: Trait-based `TerrainGenerator` powered by multi-octave Perlin noise (`noise` crate), featuring bedrock, stone, dirt, sand beaches, water, and deterministic trees streamed asynchronously on `AsyncComputeTaskPool`.
- **Async Meshing with Face Culling & Smooth AO (`meshing`)**: `3×3×3` neighborhood snapshots, hidden-face culling, Minecraft-style 4-level per-vertex Ambient Occlusion with quad diagonal flipping, directional face shading, and a shared vertex-colored PBR material (1 draw call per chunk).
- **First-Person Controller & Physics (`player`)**: Smooth mouse look (`AccumulatedMouseMotion`), cursor lock/unlock (`CursorOptions`), walk/sprint/jump with gravity, fly mode toggle, and axis-separated AABB voxel collision.
- **Voxel Interaction (`interaction`)**: Exact 3D Amanatides & Woo DDA raycasting, wireframe block highlight gizmo, left-click break, right-click place (with player-overlap prevention), and hotbar key selection (`1`–`7`).
- **HUD & Telemetry (`ui`)**: Centered crosshair, FPS/position/chunk/mode debug panel, and 7-slot colored block hotbar.
- **Live Settings Panel (`settings_panel`)**: Toggleable native in-game panel (`Tab`) for tweaking terrain generation (`Seed`, `Render Distance`, `Sea Level`, `Height Scale`, `Noise Freq`, live `Regenerate World`), player physics (`Walk Speed`, `Jump Speed`, `Gravity`, `Fly Speed`, `Mouse Sens`), and lighting/atmosphere (`Sun Angle`, `Sun Light`, `Ambient`, `Shadows`).

## Controls

| Input | Action |
| :--- | :--- |
| `Tab` | Toggle live Settings Panel (auto-unlocks cursor) |
| Left Click (when unlocked) | Capture / lock mouse cursor |
| `Esc` | Release / unlock mouse cursor |
| `W` `A` `S` `D` | Move horizontally |
| `Space` | Jump (Walk mode) / Fly up (Fly mode) |
| `Left Shift` | Sprint (Walk mode) / Fly down (Fly mode) |
| `Left Ctrl` | Fly down (Fly mode) |
| `F` | Toggle Walk / Fly mode |
| `1` – `7` | Select block on hotbar |
| Left Click (when locked) | Break targeted block |
| Right Click (when locked) | Place selected block on targeted face |

## Prerequisites

- **Rust toolchain** (`rustc` and `cargo` via [rustup](https://rustup.rs/))
- **macOS**: Xcode Command Line Tools (`xcode-select --install`)
- **Linux**: Bevy's standard windowing/audio dev packages (`libasound2-dev`, `libudev-dev`, `libwayland-dev` or X11 libs)

## Build, Run & Test

```bash
# Run unit tests
cargo test

# Run lints across all targets
cargo clippy --all-targets

# Build and launch the game (dev profile uses opt-level=3 for dependencies)
cargo run

# Build optimized release binary
cargo build --release
```

## Project Structure

```text
Bevy_Test_Game/
├── Cargo.toml
├── README.md
├── docs/
│   ├── ARCHITECTURE.md   # Technical deep dive & data flow diagram
│   ├── EXTENDING.md      # Recipes for adding blocks, biomes, greedy meshing & storage
│   ├── ROADMAP.md        # Milestone tracker & future phases
│   └── GUIDE_FA.md       # Persian (Farsi) quick-start guide
└── src/
    ├── main.rs           # App bootstrap, lighting, window config & plugin wiring
    ├── lib.rs            # Public module exports
    ├── blocks/mod.rs     # BlockId, BlockDefinition, BlockRegistry, BlocksPlugin
    ├── world/
    │   ├── mod.rs        # VoxelWorld resource & dirty-neighbor propagation
    │   └── chunk.rs      # ChunkData storage & Euclidean coordinate helpers
    ├── worldgen/mod.rs   # TerrainGenerator trait, Perlin terrain, async streaming
    ├── meshing/mod.rs    # ChunkNeighborhood, face culling, AO & async meshing
    ├── player/mod.rs     # FPS camera, cursor lock, movement & AABB collision
    ├── interaction/mod.rs# DDA raycast, highlight gizmo, break/place & hotbar keys
    ├── settings_panel/mod.rs # Toggleable live settings panel (world, physics, sky)
    └── ui/mod.rs         # Crosshair, debug overlay & hotbar UI
```

## Documentation

- [Architecture Guide](docs/ARCHITECTURE.md)
- [Extending the Game](docs/EXTENDING.md)
- [Development Roadmap](docs/ROADMAP.md)
- [راهنمای فارسی (Persian Guide)](docs/GUIDE_FA.md)
