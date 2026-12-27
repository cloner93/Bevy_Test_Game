//! Minimal HUD: centered crosshair, debug telemetry text, block hotbar, and keyboard helper.

pub mod catalog;

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use crate::blocks::{BlockRegistry, PlayerHotbar};
use crate::player::{CursorLockState, Player};
use crate::world::{VoxelWorld, world_to_chunk_pos};
pub use catalog::MaterialCatalogState;

/// Tracks whether the gameplay keyboard-shortcut helper card is expanded.
#[derive(Resource, Debug)]
pub struct KeyHelperState {
    pub expanded: bool,
}

impl Default for KeyHelperState {
    fn default() -> Self {
        Self { expanded: true }
    }
}

#[derive(Component)]
struct HudInfoText;

#[derive(Component, Copy, Clone)]
struct HotbarSlotBorder(usize);

#[derive(Component, Copy, Clone)]
struct HotbarSlotSwatch(usize);

#[derive(Component)]
struct GameplayKeyHelperRoot;

#[derive(Component)]
struct GameplayKeyHelperExpanded;

#[derive(Component)]
struct GameplayKeyHelperCollapsed;

#[derive(Component)]
struct CursorLockKeyText;

#[derive(Component)]
struct CursorLockDescText;

/// Spawns a single keycap badge plus action description (reused across HUD, Map, and Settings).
pub fn spawn_key_chip(parent: &mut ChildSpawnerCommands, key: &str, desc: &str) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(5.0),
            ..default()
        })
        .with_children(|item| {
            item.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(Color::srgba(0.62, 0.76, 0.96, 0.55)),
                BackgroundColor(Color::srgba(0.16, 0.22, 0.34, 0.92)),
            ))
            .with_children(|cap| {
                cap.spawn((
                    Text::new(key),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });

            item.spawn((
                Text::new(desc),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.82, 0.88, 0.96)),
            ));
        });
}

/// Spawns a wrapping row of styled keyboard shortcut badges.
pub fn spawn_key_helper_grid(parent: &mut ChildSpawnerCommands, entries: &[(&str, &str)]) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(10.0),
            row_gap: Val::Px(5.0),
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|grid| {
            for &(key, desc) in entries {
                spawn_key_chip(grid, key, desc);
            }
        });
}

fn setup_ui(mut commands: Commands, registry: Res<BlockRegistry>, hotbar: Res<PlayerHotbar>) {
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

    // Top-left debug telemetry overlay.
    commands
        .spawn((
            Pickable::IGNORE,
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
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });

    // Bottom-left gameplay keyboard shortcut helper (toggleable with H).
    commands
        .spawn((
            GameplayKeyHelperRoot,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(12.0),
                left: Val::Px(12.0),
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|root| {
            // Expanded card.
            root.spawn((
                GameplayKeyHelperExpanded,
                Node {
                    width: Val::Px(264.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.48, 0.62, 0.82, 0.45)),
                BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.78)),
            ))
            .with_children(|card| {
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("CONTROLS"),
                        TextFont {
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.62, 0.80, 1.0)),
                    ));
                    hdr.spawn((
                        Text::new("[H] Hide"),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.66, 0.74, 0.86)),
                    ));
                });

                spawn_key_helper_grid(
                    card,
                    &[
                        ("WASD", "Move"),
                        ("Space", "Jump / Up"),
                        ("Shift", "Sprint / Down"),
                        ("F", "Fly Mode"),
                        ("LMB", "Break"),
                        ("RMB", "Place"),
                        ("1-9", "Hotbar"),
                        ("B", "Materials"),
                        ("M", "World Map"),
                        ("X", "Scan Site"),
                        ("V", "1st/3rd View"),
                        ("G", "Weather"),
                        ("F3", "Dev Mode"),
                        ("Tab", "Settings"),
                    ],
                );

                // Dynamic cursor lock hint row.
                card.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(5.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.62, 0.76, 0.96, 0.55)),
                        BackgroundColor(Color::srgba(0.16, 0.22, 0.34, 0.92)),
                    ))
                    .with_children(|cap| {
                        cap.spawn((
                            CursorLockKeyText,
                            Text::new("Click"),
                            TextFont {
                                font_size: FontSize::Px(10.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                    row.spawn((
                        CursorLockDescText,
                        Text::new("Lock Cursor"),
                        TextFont {
                            font_size: FontSize::Px(10.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.82, 0.88, 0.96)),
                    ));
                });
            });

            // Collapsed pill.
            root.spawn((
                GameplayKeyHelperCollapsed,
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    display: Display::None,
                    ..default()
                },
                BorderColor::all(Color::srgba(0.48, 0.62, 0.82, 0.45)),
                BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.74)),
            ))
            .with_children(|pill| {
                spawn_key_chip(pill, "H", "Show Controls");
            });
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
            for (slot, &block_id) in hotbar.slots.iter().enumerate() {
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
                        HotbarSlotSwatch(slot),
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_key_helper(
    keys: Res<ButtonInput<KeyCode>>,
    lock_state: Res<CursorLockState>,
    map_state: Option<Res<crate::exploration::WorldMapState>>,
    catalog_state: Res<MaterialCatalogState>,
    mut helper_state: ResMut<KeyHelperState>,
    mut root_q: Query<
        &mut Node,
        (
            With<GameplayKeyHelperRoot>,
            Without<GameplayKeyHelperExpanded>,
            Without<GameplayKeyHelperCollapsed>,
        ),
    >,
    mut expanded_q: Query<
        &mut Node,
        (
            With<GameplayKeyHelperExpanded>,
            Without<GameplayKeyHelperRoot>,
            Without<GameplayKeyHelperCollapsed>,
        ),
    >,
    mut collapsed_q: Query<
        &mut Node,
        (
            With<GameplayKeyHelperCollapsed>,
            Without<GameplayKeyHelperRoot>,
            Without<GameplayKeyHelperExpanded>,
        ),
    >,
    mut cursor_key_q: Query<&mut Text, (With<CursorLockKeyText>, Without<CursorLockDescText>)>,
    mut cursor_desc_q: Query<&mut Text, (With<CursorLockDescText>, Without<CursorLockKeyText>)>,
) {
    let modal_open = map_state.is_some_and(|m| m.open) || catalog_state.open;
    if !modal_open && keys.just_pressed(KeyCode::KeyH) {
        helper_state.expanded = !helper_state.expanded;
    }

    if let Ok(mut root) = root_q.single_mut() {
        root.display = if modal_open {
            Display::None
        } else {
            Display::Flex
        };
    }
    if let Ok(mut exp) = expanded_q.single_mut() {
        exp.display = if helper_state.expanded {
            Display::Flex
        } else {
            Display::None
        };
    }
    if let Ok(mut col) = collapsed_q.single_mut() {
        col.display = if helper_state.expanded {
            Display::None
        } else {
            Display::Flex
        };
    }

    if let Ok(mut key_txt) = cursor_key_q.single_mut() {
        **key_txt = if lock_state.locked {
            "Esc".to_string()
        } else {
            "Click".to_string()
        };
    }
    if let Ok(mut desc_txt) = cursor_desc_q.single_mut() {
        **desc_txt = if lock_state.locked {
            "Unlock Cursor".to_string()
        } else {
            "Lock Cursor".to_string()
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn update_hud(
    diagnostics: Res<DiagnosticsStore>,
    world: Res<VoxelWorld>,
    registry: Res<BlockRegistry>,
    hotbar: Res<PlayerHotbar>,
    exploration: Option<Res<crate::exploration::ExplorationState>>,
    atmosphere: Option<Res<crate::atmosphere::AtmosphereState>>,
    dev_tools: Option<Res<crate::dev_tools::DevToolsState>>,
    player_q: Query<(&Player, &Transform)>,
    mut text_q: Query<&mut Text, With<HudInfoText>>,
    mut slot_q: Query<(&HotbarSlotBorder, &mut BorderColor)>,
    mut swatch_q: Query<(&HotbarSlotSwatch, &mut BackgroundColor)>,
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
    let mode = if player.fly_mode {
        "Fly"
    } else if player.in_water {
        "Swim"
    } else {
        "Walk"
    };
    let view_label = if player.third_person { "3rd" } else { "1st" };
    let selected_idx = player.selected_slot.min(hotbar.slots.len() - 1);
    let selected_block = registry.get(hotbar.get(selected_idx)).name;

    let (biome_name, biomes_found, landmarks_found) = if let Some(exp) = exploration.as_deref() {
        (
            exp.current_biome.name(),
            exp.discovered_biomes.len(),
            exp.discovered_landmarks.len(),
        )
    } else {
        ("Plains", 0, 0)
    };

    let weather_label = atmosphere
        .as_deref()
        .map(|a| a.weather.label())
        .unwrap_or("Clear");

    let dev_line = if let Some(dev) = dev_tools.as_deref()
        && dev.enabled
    {
        format!(
            "\n[DEV MODE] Dirty: {} | Trail: {} pts | FullMap: {}",
            world.dirty_chunk_count(),
            dev.trail.len(),
            if dev.reveal_full_map { "ON" } else { "OFF" }
        )
    } else {
        String::new()
    };

    if let Ok(mut text) = text_q.single_mut() {
        **text = format!(
            "FPS: {fps:.0}\nPos: {:.1}, {:.1}, {:.1}\nChunk: {}, {}, {}\nBiome: {biome_name} | Weather: {weather_label}\nBiomes: {biomes_found}/{} | Landmarks: {landmarks_found}\nLoaded: {} | Mode: {mode} ({view_label})\nBlock: [{}/{}] {selected_block}{dev_line}",
            pos.x,
            pos.y,
            pos.z,
            chunk.x,
            chunk.y,
            chunk.z,
            crate::worldgen::Biome::ALL.len(),
            world.loaded_chunk_count(),
            selected_idx + 1,
            hotbar.slots.len(),
        );
    }

    for (slot_marker, mut border) in &mut slot_q {
        *border = BorderColor::all(if slot_marker.0 == player.selected_slot {
            Color::WHITE
        } else {
            Color::srgba(0.22, 0.24, 0.28, 0.8)
        });
    }

    if hotbar.is_changed() {
        for (swatch_marker, mut bg) in &mut swatch_q {
            let def = registry.get(hotbar.get(swatch_marker.0));
            bg.0 = Color::LinearRgba(LinearRgba::from_f32_array(def.top_color));
        }
    }
}

/// Plugin rendering the crosshair, debug telemetry, hotbar, material catalog, and keyboard helper UI.
pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KeyHelperState>()
            .init_resource::<MaterialCatalogState>()
            .add_systems(Startup, (setup_ui, catalog::setup_material_catalog))
            .add_observer(catalog::on_catalog_action)
            .add_systems(
                Update,
                (
                    catalog::toggle_material_catalog,
                    catalog::sync_catalog_rows_from_registry,
                    catalog::scroll_material_catalog,
                    catalog::update_catalog_ui,
                    catalog::update_catalog_schematic_preview,
                    update_hud,
                    update_key_helper,
                )
                    .chain(),
            );
    }
}
