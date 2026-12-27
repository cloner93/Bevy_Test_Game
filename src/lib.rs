//! Modular voxel game engine foundation built on Bevy 0.20.
//!
//! Each subsystem is exposed as a standalone Bevy [`Plugin`](bevy::app::Plugin)
//! so features like biomes, greedy meshing, texture atlases, persistence, and
//! multiplayer can be layered on without rewriting the core data model.

pub mod atmosphere;
pub mod blocks;
pub mod core;
pub mod dev_tools;
pub mod exploration;
pub mod interaction;
pub mod meshing;
pub mod player;
pub mod settings_panel;
pub mod ui;
pub mod wildlife;
pub mod world;
pub mod worldgen;
