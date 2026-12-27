# Development Roadmap

This roadmap tracks completed foundation milestones and recommended next steps.

## Phase 1 — Core Foundation (Completed)
- [x] Modular Bevy 0.20 plugin architecture (`blocks`, `world`, `worldgen`, `meshing`, `player`, `interaction`, `ui`)
- [x] Fast-dev Cargo profile (`opt-level = 1` crate, `opt-level = 3` dependencies)
- [x] Data-driven `BlockRegistry` with 9 block definitions (`Air`, `Grass`, `Dirt`, `Stone`, `Sand`, `Water`, `Wood`, `Leaves`, `Bedrock`)
- [x] Flat `16×16×16` `ChunkData` wrapped in `Arc` for O(1) copy-on-write snapshots
- [x] Euclidean coordinate helpers supporting negative world coordinates

## Phase 2 — Infinite World & Meshing (Completed)
- [x] Multi-octave Perlin heightmap terrain generator with beaches, water, and deterministic trees
- [x] Async chunk streaming & unloading around the player on `AsyncComputeTaskPool`
- [x] Async meshing with `3×3×3` neighborhood snapshots
- [x] Hidden-face culling and cross-chunk boundary dirty propagation
- [x] Minecraft-style 4-level vertex Ambient Occlusion with quad diagonal flipping
- [x] Shared vertex-colored material (1 draw call per chunk)

## Phase 3 — Physics & Interaction (Completed)
- [x] First-person camera with cursor lock/unlock and `AccumulatedMouseMotion`
- [x] Walk, sprint, jump, gravity, and fly-mode toggle (`F`)
- [x] Axis-separated AABB voxel collision resolution
- [x] 3D Amanatides & Woo DDA raycasting with wireframe highlight gizmo
- [x] Block breaking, block placement (with player-overlap check), and hotbar selection (`1`–`7`)
- [x] Minimal crosshair, debug HUD, and colored block hotbar

## Phase 4 — Visuals & Performance Polish (Next)
- [ ] Pixel-art `Texture Atlas` or `Texture Array` with nearest-neighbor sampling
- [ ] Separate translucent water pass with gentle wave shader
- [ ] Greedy meshing for large render distances (`12+` chunks)
- [ ] 3D cave carving, ore veins, and multi-biome terrain
- [ ] Cross-chunk tree/structure placement using pending decoration queues
- [x] Live in-game sun angle & sky color blending (via Settings Panel)
- [ ] Automated day/night sun cycle and distance fog matching sky horizon

## Phase 5 — Gameplay & Persistence
- [ ] World save/load (`storage` plugin with RLE + compression)
- [ ] Inventory, crafting recipes, and block drop entities
- [ ] Sound effects (footsteps, breaking, placing, ambient wind)
- [ ] Voxel flood-fill lighting (sunlight + torchlight channels)
- [x] Live world seed selector, terrain scale/frequency, and render-distance controls (via `Tab` Settings Panel)
- [ ] Pause menu & persistent settings file

## Phase 6 — Advanced Systems
- [ ] Workspace split (`voxel_core`, `voxel_client`, `voxel_server`)
- [ ] Headless authoritative server & multiplayer chunk delta sync
- [ ] Entities, mobs, pathfinding, and AI behaviors
- [ ] Modding support via RON/JSON data packs or scripting
