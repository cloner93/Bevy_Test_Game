//! Global [`SystemSet`] ordering shared across all engine plugins.

use bevy::prelude::*;

/// Ordered frame execution stages in [`Update`].
///
/// Plugins schedule their systems into these stages so inter-plugin ordering
/// is explicit and deterministic (eliminating 1-frame lags and resource races).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameSet {
    /// Modal toggles, cursor lock transitions, and raw input capture.
    Input,
    /// Gameplay actions: mouse look, block editing, hotbar selection, scanner, shortcuts.
    Gameplay,
    /// Async chunk streaming/polling and exploration state updates.
    WorldUpdate,
    /// Async chunk mesh dispatch and finished mesh application.
    Meshing,
    /// Lighting, sky/weather visuals, articulated avatar/camera, wildlife animation, gizmos.
    Presentation,
    /// HUD, compass, minimap/worldmap textures, catalog, and settings UI sync.
    UiSync,
}
