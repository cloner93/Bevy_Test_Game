//! Shared engine infrastructure: global system ordering, modal/cursor state,
//! cross-module events/messages, and deterministic math utilities.

pub mod events;
pub mod math;
pub mod schedule;
pub mod ui_state;

use bevy::prelude::*;

pub use events::{BlockChanged, ExplorationDirty, RegenerateWorld, TeleportPlayer};
pub use math::hash_u32;
pub use schedule::GameSet;
pub use ui_state::{ActiveModal, CursorLockState, ModalKind};

/// Plugin configuring global [`GameSet`] ordering, modal/cursor management, and core messages.
pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            (
                GameSet::Input,
                GameSet::Gameplay,
                GameSet::WorldUpdate,
                GameSet::Meshing,
                GameSet::Presentation,
                GameSet::UiSync,
            )
                .chain(),
        )
        .init_resource::<ActiveModal>()
        .init_resource::<CursorLockState>()
        .add_message::<BlockChanged>()
        .add_message::<ExplorationDirty>()
        .add_systems(Update, ui_state::manage_cursor_lock.in_set(GameSet::Input));
    }
}
