//! Minimal HUD: centered crosshair, debug telemetry text, and block hotbar.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use crate::blocks::{BlockRegistry, HOTBAR_BLOCKS};
use crate::player::{CursorLockState, Player};
use crate::world::{VoxelWorld, world_to_chunk_pos};

#[derive(Component)]
struct HudInfoText;

#[derive(Component, Copy, Clone)]
struct HotbarSlotBorder(usize);

fn setup_ui(mut commands: Commands, registry: Res<BlockRegistry>) {
    // Center crosshair (two thin intersecting rectangles).
    commands
        .spawn((
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(16.0),
                    height: Val::Px(2.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(2.0),
                    height: Val::Px(16.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
            ));
        });

    // Top-left debug overlay.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                left: Val::Px(12.0),
                padding: UiRect::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.55)),
        ))
        .with_children(|parent| {
            parent.spawn((
                HudInfoText,
                Text::new("Initializing..."),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });

    // Bottom hotbar.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(16.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|bar| {
            for (slot, &block_id) in HOTBAR_BLOCKS.iter().enumerate() {
                let def = registry.get(block_id);
                let swatch = Color::LinearRgba(LinearRgba::from_f32_array(def.top_color));
                bar.spawn((
                    HotbarSlotBorder(slot),
                    Node {
                        width: Val::Px(48.0),
                        height: Val::Px(48.0),
                        border: UiRect::all(Val::Px(3.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(if slot == 0 {
                        Color::WHITE
                    } else {
                        Color::srgba(0.2, 0.2, 0.2, 0.8)
                    }),
                    BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.72)),
                ))
                .with_children(|cell| {
                    cell.spawn((
                        Node {
                            width: Val::Px(28.0),
                            height: Val::Px(28.0),
                            justify_content: JustifyContent::FlexEnd,
                            align_items: AlignItems::FlexEnd,
                            ..default()
                        },
                        BackgroundColor(swatch),
                    ))
                    .with_children(|inner| {
                        inner.spawn((
                            Text::new(format!("{}", slot + 1)),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                });
            }
        });
}

fn update_hud(
    diagnostics: Res<DiagnosticsStore>,
    world: Res<VoxelWorld>,
    registry: Res<BlockRegistry>,
    lock_state: Res<CursorLockState>,
    player_q: Query<(&Player, &Transform)>,
    mut text_q: Query<&mut Text, With<HudInfoText>>,
    mut slot_q: Query<(&HotbarSlotBorder, &mut BorderColor)>,
) {
    let Ok((player, tf)) = player_q.single() else {
        return;
    };
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let pos = tf.translation;
    let chunk = world_to_chunk_pos(pos.floor().as_ivec3());
    let mode = if player.fly_mode { "Fly" } else { "Walk" };
    let cursor_hint = if lock_state.locked {
        "ESC: unlock cursor"
    } else {
        "Click: lock cursor"
    };
    let selected_block = registry.get(HOTBAR_BLOCKS[player.selected_slot]).name;

    if let Ok(mut text) = text_q.single_mut() {
        **text = format!(
            "FPS: {fps:.0}\nPos: {:.1}, {:.1}, {:.1}\nChunk: {}, {}, {}\nLoaded: {} | Mode: {mode}\nBlock: [{}/7] {selected_block}\nWASD: Move | Space: Jump/Up | Shift: Sprint/Down | F: Fly\nLMB: Break | RMB: Place | Tab: Settings | {cursor_hint}",
            pos.x,
            pos.y,
            pos.z,
            chunk.x,
            chunk.y,
            chunk.z,
            world.loaded_chunk_count(),
            player.selected_slot + 1,
        );
    }

    for (slot_marker, mut border) in &mut slot_q {
        *border = BorderColor::all(if slot_marker.0 == player.selected_slot {
            Color::WHITE
        } else {
            Color::srgba(0.22, 0.24, 0.28, 0.8)
        });
    }
}

/// Plugin rendering the crosshair, debug telemetry, and hotbar UI.
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_ui)
            .add_systems(Update, update_hud);
    }
}
