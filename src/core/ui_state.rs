//! Unified modal overlay state and single-owner mouse cursor lock management.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

/// Mutually exclusive modal UI overlays that capture mouse focus when open.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum ModalKind {
    #[default]
    None,
    Settings,
    WorldMap,
    MaterialCatalog,
}

/// Authoritative tracker for whichever modal overlay is currently open.
///
/// Adding a new modal overlay in the future only requires adding a variant to
/// [`ModalKind`] — gameplay, cursor locking, and other modals automatically
/// respect it without cross-module coupling.
#[derive(Resource, Default, Debug)]
pub struct ActiveModal {
    pub current: ModalKind,
}

impl ActiveModal {
    #[inline]
    pub fn is_open(&self, kind: ModalKind) -> bool {
        self.current == kind
    }

    #[inline]
    pub fn any_open(&self) -> bool {
        self.current != ModalKind::None
    }

    /// Toggles `kind`: closes it if already active, otherwise switches to it.
    pub fn toggle(&mut self, kind: ModalKind) -> bool {
        if self.current == kind {
            self.current = ModalKind::None;
            false
        } else {
            self.current = kind;
            true
        }
    }

    #[inline]
    pub fn close(&mut self) {
        self.current = ModalKind::None;
    }
}

/// Tracks whether the mouse cursor is currently captured for FPS look.
#[derive(Resource, Default, Debug)]
pub struct CursorLockState {
    pub locked: bool,
    /// True only on the frame the cursor transitioned from unlocked to locked,
    /// preventing the click-to-capture from also breaking a block.
    pub just_locked: bool,
}

/// Single authoritative system managing [`CursorOptions`] and [`CursorLockState`].
///
/// - Opening any modal automatically unlocks the cursor.
/// - Pressing `Escape` unlocks the cursor (if locked) or closes the active modal.
/// - Left-clicking the viewport when unlocked and no modal is open captures the cursor.
pub(super) fn manage_cursor_lock(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut modal: ResMut<ActiveModal>,
    mut lock_state: ResMut<CursorLockState>,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    lock_state.just_locked = false;
    let Ok(mut cursor) = cursor_q.single_mut() else {
        return;
    };

    if modal.any_open() {
        if lock_state.locked || cursor.grab_mode != CursorGrabMode::None || !cursor.visible {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
            lock_state.locked = false;
        }
        if keys.just_pressed(KeyCode::Escape) {
            modal.close();
        }
        return;
    }

    if keys.just_pressed(KeyCode::Escape) && lock_state.locked {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
        lock_state.locked = false;
    } else if mouse.just_pressed(MouseButton::Left) && !lock_state.locked {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
        lock_state.locked = true;
        lock_state.just_locked = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_modal_enforces_mutual_exclusion_and_toggle() {
        let mut modal = ActiveModal::default();
        assert!(!modal.any_open());
        assert!(modal.is_open(ModalKind::None));

        assert!(modal.toggle(ModalKind::Settings));
        assert!(modal.is_open(ModalKind::Settings));
        assert!(modal.any_open());

        // Switching directly to another modal closes the previous one.
        assert!(modal.toggle(ModalKind::WorldMap));
        assert!(modal.is_open(ModalKind::WorldMap));
        assert!(!modal.is_open(ModalKind::Settings));

        // Toggling the active modal closes it.
        assert!(!modal.toggle(ModalKind::WorldMap));
        assert!(!modal.any_open());
    }
}
