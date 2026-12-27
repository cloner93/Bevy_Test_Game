//! Compass bar, discovery toast banner, live minimap, and fullscreen interactive World Map.

use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::{Pressed, UiGlobalTransform};
use bevy::ui_widgets::{Activate, Button as UiButton};
use bevy::window::PrimaryWindow;

use crate::blocks::BlockRegistry;
use crate::core::{ActiveModal, ModalKind, TeleportPlayer};
use crate::dev_tools::DevToolsState;
use crate::exploration::map_renderer::render_map_buffer;
use crate::exploration::{
    ExplorationState, MAP_CELL_SIZE, Waypoint, WorldMapState, cardinal_label_for_delta,
    relative_bearing, world_xz_to_cell,
};
use crate::player::Player;
use crate::ui::theme::{
    BTN_ACCENT, BTN_NORMAL, PANEL_BG, SECTION_COLOR, button_bg_color, create_nearest_rgba_image,
};
use crate::worldgen::{ActiveGenerator, Biome};

const MINIMAP_TEX_SIZE: usize = 80;
const MINIMAP_DISPLAY_PX: f32 = 160.0;
const WORLD_MAP_TEX_SIZE: usize = 256;
const WORLD_MAP_DISPLAY_PX: f32 = 512.0;

const COMPASS_WIDTH_PX: f32 = 380.0;
const COMPASS_HALF_WIDTH_PX: f32 = COMPASS_WIDTH_PX * 0.5;
const COMPASS_FOV_RAD: f32 = std::f32::consts::FRAC_PI_2; // ±90 deg visible along the bar.

const LANDMARK_LIST_SLOTS: usize = 7;
const COMPASS_LANDMARK_SLOTS: usize = 3;

/// Texture handles backing the live minimap and fullscreen World Map images.
#[derive(Resource, Clone)]
pub struct MapTextures {
    pub minimap_handle: Handle<Image>,
    pub worldmap_handle: Handle<Image>,
}

#[derive(Component)]
pub(super) struct CompassRoot;

#[derive(Component)]
pub(super) struct CompassSubText;

#[derive(Component, Copy, Clone)]
pub(super) struct CompassCardinal {
    world_dir_xz: Vec2,
}

#[derive(Component, Copy, Clone)]
pub(super) enum CompassMarker {
    Waypoint,
    Scan,
    Landmark(usize),
}

#[derive(Component)]
pub(super) struct CompassMarkerDist;

#[derive(Component)]
pub(super) struct DiscoveryToastRoot;

#[derive(Component)]
pub(super) struct ToastCategoryText;

#[derive(Component)]
pub(super) struct ToastTitleText;

#[derive(Component)]
pub(super) struct ToastSubtitleText;

#[derive(Component)]
pub(super) struct MinimapRoot;

#[derive(Component)]
pub(super) struct MinimapSummaryText;

#[derive(Component)]
pub(super) struct WorldMapRoot;

#[derive(Component)]
pub(super) struct WorldMapCanvas;

#[derive(Component)]
pub(super) struct MapCursorInfoText;

#[derive(Component)]
pub(super) struct MapStatsText;

#[derive(Component, Copy, Clone)]
pub(super) struct BiomeChecklistText(Biome);

#[derive(Component, Copy, Clone)]
pub(super) struct BiomeChecklistSwatch(Biome);

#[derive(Component, Copy, Clone, Debug)]
pub enum MapAction {
    ScanNearest,
    CenterPlayer,
    ClearWaypoint,
    TeleportWaypoint,
    ZoomIn,
    ZoomOut,
    PinLandmark(usize),
}

impl MapAction {
    fn is_accent(self) -> bool {
        matches!(self, MapAction::ScanNearest | MapAction::TeleportWaypoint)
    }
}

#[derive(Component, Copy, Clone)]
pub(super) struct LandmarkSlotText(usize);

fn create_map_image(size: usize) -> Image {
    create_nearest_rgba_image(size, size, [13, 17, 25, 245])
}

pub(super) fn setup_exploration_ui(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let minimap_handle = images.add(create_map_image(MINIMAP_TEX_SIZE));
    let worldmap_handle = images.add(create_map_image(WORLD_MAP_TEX_SIZE));
    commands.insert_resource(MapTextures {
        minimap_handle: minimap_handle.clone(),
        worldmap_handle: worldmap_handle.clone(),
    });

    // --- A. Top-Center Compass Bar ---
    commands
        .spawn((
            CompassRoot,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(10.0),
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(3.0),
                ..default()
            },
        ))
        .with_children(|container| {
            container
                .spawn((
                    Node {
                        width: Val::Px(COMPASS_WIDTH_PX),
                        height: Val::Px(34.0),
                        border: UiRect::all(Val::Px(1.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.55, 0.68, 0.85, 0.45)),
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.72)),
                ))
                .with_children(|bar| {
                    // Center notch tick.
                    bar.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(COMPASS_HALF_WIDTH_PX - 1.0),
                            top: Val::Px(0.0),
                            width: Val::Px(2.0),
                            height: Val::Px(7.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                    ));

                    // 8 cardinal direction ticks.
                    let cardinals: [(&str, Vec2, Color); 8] = [
                        ("N", Vec2::new(0.0, -1.0), Color::srgb(1.0, 0.46, 0.40)),
                        ("NE", Vec2::new(1.0, -1.0).normalize(), Color::srgb(0.84, 0.88, 0.94)),
                        ("E", Vec2::new(1.0, 0.0), Color::WHITE),
                        ("SE", Vec2::new(1.0, 1.0).normalize(), Color::srgb(0.84, 0.88, 0.94)),
                        ("S", Vec2::new(0.0, 1.0), Color::WHITE),
                        ("SW", Vec2::new(-1.0, 1.0).normalize(), Color::srgb(0.84, 0.88, 0.94)),
                        ("W", Vec2::new(-1.0, 0.0), Color::WHITE),
                        ("NW", Vec2::new(-1.0, -1.0).normalize(), Color::srgb(0.84, 0.88, 0.94)),
                    ];
                    for (label, dir, color) in cardinals {
                        bar.spawn((
                            CompassCardinal { world_dir_xz: dir },
                            Text::new(label),
                            TextFont {
                                font_size: FontSize::Px(if label.len() == 1 { 13.0 } else { 10.0 }),
                                ..default()
                            },
                            TextColor(color),
                            Node {
                                position_type: PositionType::Absolute,
                                top: Val::Px(8.0),
                                left: Val::Px(0.0),
                                width: Val::Px(24.0),
                                justify_content: JustifyContent::Center,
                                display: Display::None,
                                ..default()
                            },
                        ));
                    }

                    // Dynamic compass markers (waypoint, scanner signal, closest 3 landmarks).
                    spawn_compass_marker(
                        bar,
                        CompassMarker::Waypoint,
                        "◆",
                        Color::srgb(0.26, 0.94, 1.0),
                    );
                    spawn_compass_marker(
                        bar,
                        CompassMarker::Scan,
                        "?",
                        Color::srgb(1.0, 0.62, 0.16),
                    );
                    for i in 0..COMPASS_LANDMARK_SLOTS {
                        spawn_compass_marker(
                            bar,
                            CompassMarker::Landmark(i),
                            "★",
                            Color::srgb(1.0, 0.84, 0.25),
                        );
                    }
                });

            // Sub-bar showing current biome and active navigation target distance.
            container
                .spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.58)),
                ))
                .with_children(|sub| {
                    sub.spawn((
                        CompassSubText,
                        Text::new("Plains"),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.90, 0.94, 1.0)),
                    ));
                });
        });

    // --- B. Discovery Toast Banner ---
    commands
        .spawn((
            DiscoveryToastRoot,
            Pickable::IGNORE,
            GlobalZIndex(15),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(74.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    min_width: Val::Px(290.0),
                    padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                    border: UiRect::left(Val::Px(4.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    ..default()
                },
                BorderColor::all(Color::srgb(1.0, 0.82, 0.24)),
                BackgroundColor(Color::srgba(0.05, 0.07, 0.12, 0.88)),
            ))
            .with_children(|card| {
                card.spawn((
                    ToastCategoryText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.82, 0.24)),
                ));
                card.spawn((
                    ToastTitleText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                card.spawn((
                    ToastSubtitleText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.80, 0.86, 0.94)),
                ));
            });
        });

    // --- C. Top-Right Minimap ---
    commands
        .spawn((
            MinimapRoot,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                right: Val::Px(12.0),
                padding: UiRect::all(Val::Px(6.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.50, 0.64, 0.82, 0.50)),
            BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.78)),
        ))
        .with_children(|card| {
            card.spawn((
                ImageNode::new(minimap_handle),
                Node {
                    width: Val::Px(MINIMAP_DISPLAY_PX),
                    height: Val::Px(MINIMAP_DISPLAY_PX),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.32, 0.42, 0.56, 0.60)),
            ));
            card.spawn((
                MinimapSummaryText,
                Text::new("Biomes 0/6 · POIs 0"),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.92, 0.95, 1.0)),
            ));
            card.spawn((
                Text::new("[M] Map   [X] Scan"),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.78, 0.92)),
            ));
        });

    // --- D. Fullscreen Interactive World Map ---
    commands
        .spawn((
            WorldMapRoot,
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.015, 0.024, 0.04, 0.74)),
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        width: Val::Px(820.0),
                        height: Val::Px(626.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.45, 0.60, 0.80, 0.60)),
                    BackgroundColor(PANEL_BG),
                ))
                .with_children(|outer| {
                    outer
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            column_gap: Val::Px(14.0),
                            ..default()
                        })
                        .with_children(|modal| {
                    // Left column: interactive fog-of-war canvas.
                    modal
                        .spawn(Node {
                            width: Val::Px(514.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|left| {
                            left.spawn(Node {
                                width: Val::Percent(100.0),
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|hdr| {
                                hdr.spawn((
                                    Text::new("World Map — Fog of War"),
                                    TextFont {
                                        font_size: FontSize::Px(16.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                                hdr.spawn((
                                    Text::new("[M] or [Esc] to close"),
                                    TextFont {
                                        font_size: FontSize::Px(11.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.68, 0.76, 0.88)),
                                ));
                            });

                            left.spawn((
                                WorldMapCanvas,
                                ImageNode::new(worldmap_handle),
                                Node {
                                    width: Val::Px(WORLD_MAP_DISPLAY_PX),
                                    height: Val::Px(WORLD_MAP_DISPLAY_PX),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BorderColor::all(Color::srgba(0.45, 0.58, 0.76, 0.65)),
                            ));

                            left.spawn((
                                MapCursorInfoText,
                                Text::new("LMB: Set Waypoint | RMB: Clear | WASD: Pan | +/-: Zoom"),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.84, 0.90, 0.98)),
                            ));
                        });

                    // Right sidebar: actions, progress stats, biomes, and discovered landmarks.
                    modal
                        .spawn(Node {
                            width: Val::Px(262.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|side| {
                            spawn_map_section(side, "EXPLORATION CONTROLS");
                            spawn_map_button(
                                side,
                                "Scan Undiscovered [X]",
                                MapAction::ScanNearest,
                                28.0,
                            );
                            spawn_map_button(
                                side,
                                "Center on Player [C]",
                                MapAction::CenterPlayer,
                                24.0,
                            );
                            spawn_map_button(
                                side,
                                "Clear Waypoint",
                                MapAction::ClearWaypoint,
                                24.0,
                            );
                            side.spawn((
                                UiButton,
                                Hovered::default(),
                                MapAction::TeleportWaypoint,
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Px(24.0),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    display: Display::None,
                                    ..default()
                                },
                                BackgroundColor(BTN_ACCENT),
                            ))
                            .with_children(|btn| {
                                btn.spawn((
                                    Text::new("[DEV] Teleport to Waypoint"),
                                    TextFont {
                                        font_size: FontSize::Px(11.0),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            });
                            side.spawn(Node {
                                width: Val::Percent(100.0),
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|row| {
                                spawn_half_button(row, "Zoom +", MapAction::ZoomIn);
                                spawn_half_button(row, "Zoom -", MapAction::ZoomOut);
                            });

                            spawn_map_section(side, "DISCOVERY PROGRESS");
                            side.spawn((
                                MapStatsText,
                                Text::new("Explored: 0 cells\nBiomes: 0/6 | Landmarks: 0"),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.90, 0.94, 1.0)),
                            ));

                            spawn_map_section(side, "BIOMES");
                            for biome in Biome::ALL {
                                side.spawn(Node {
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|row| {
                                    row.spawn((
                                        BiomeChecklistSwatch(biome),
                                        Node {
                                            width: Val::Px(12.0),
                                            height: Val::Px(12.0),
                                            border: UiRect::all(Val::Px(1.0)),
                                            ..default()
                                        },
                                        BorderColor::all(Color::srgba(0.7, 0.78, 0.9, 0.35)),
                                        BackgroundColor(Color::srgb(0.14, 0.17, 0.23)),
                                    ));
                                    row.spawn((
                                        BiomeChecklistText(biome),
                                        Text::new("???"),
                                        TextFont {
                                            font_size: FontSize::Px(11.0),
                                            ..default()
                                        },
                                        TextColor(Color::srgb(0.55, 0.62, 0.72)),
                                    ));
                                });
                            }

                            spawn_map_section(side, "DISCOVERED LANDMARKS");
                            for slot in 0..LANDMARK_LIST_SLOTS {
                                side.spawn((
                                    UiButton,
                                    Hovered::default(),
                                    MapAction::PinLandmark(slot),
                                    Node {
                                        width: Val::Percent(100.0),
                                        height: Val::Px(22.0),
                                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                                        align_items: AlignItems::Center,
                                        display: Display::None,
                                        ..default()
                                    },
                                    BackgroundColor(BTN_NORMAL),
                                ))
                                .with_children(|btn| {
                                    btn.spawn((
                                        LandmarkSlotText(slot),
                                        Text::new(""),
                                        TextFont {
                                            font_size: FontSize::Px(11.0),
                                            ..default()
                                        },
                                        TextColor(Color::srgb(1.0, 0.90, 0.56)),
                                    ));
                                });
                            }
                        });
                    });

                    // Dedicated World Map keyboard & mouse shortcut helper bar.
                    outer
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.40, 0.52, 0.70, 0.35)),
                            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.80)),
                        ))
                        .with_children(|bar| {
                            crate::ui::spawn_key_helper_grid(
                                bar,
                                &[
                                    ("M / Esc", "Close"),
                                    ("WASD / Arrows", "Pan"),
                                    ("Scroll / +/-", "Zoom"),
                                    ("C", "Center"),
                                    ("X", "Scan"),
                                    ("LMB", "Pin Waypoint"),
                                    ("RMB", "Clear Waypoint"),
                                ],
                            );
                        });
                });
        });
}

fn spawn_compass_marker(
    parent: &mut ChildSpawnerCommands,
    marker: CompassMarker,
    symbol: &str,
    color: Color,
) {
    parent
        .spawn((
            marker,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(2.0),
                left: Val::Px(0.0),
                width: Val::Px(32.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|m| {
            m.spawn((
                Text::new(symbol),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(color),
            ));
            m.spawn((
                CompassMarkerDist,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(8.0),
                    ..default()
                },
                TextColor(color),
            ));
        });
}

fn spawn_map_section(parent: &mut ChildSpawnerCommands, title: &str) {
    parent.spawn((
        Text::new(title),
        TextFont {
            font_size: FontSize::Px(10.0),
            ..default()
        },
        TextColor(SECTION_COLOR),
        Node {
            margin: UiRect::new(Val::Px(0.0), Val::Px(0.0), Val::Px(4.0), Val::Px(0.0)),
            ..default()
        },
    ));
}

fn spawn_map_button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: MapAction,
    height: f32,
) {
    let base = if action.is_accent() {
        BTN_ACCENT
    } else {
        BTN_NORMAL
    };
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(height),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(base),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn spawn_half_button(parent: &mut ChildSpawnerCommands, label: &str, action: MapAction) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            Node {
                flex_grow: 1.0,
                height: Val::Px(24.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BTN_NORMAL),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

pub(super) fn toggle_world_map(
    keys: Res<ButtonInput<KeyCode>>,
    mut modal: ResMut<ActiveModal>,
    mut map_state: ResMut<WorldMapState>,
    mut exploration: ResMut<ExplorationState>,
    mut root_q: Query<&mut Node, With<WorldMapRoot>>,
) {
    if keys.just_pressed(KeyCode::KeyM) && modal.toggle(ModalKind::WorldMap) {
        map_state.pan_offset_cells = Vec2::ZERO;
        exploration.map_dirty = true;
    }

    if let Ok(mut node) = root_q.single_mut() {
        let target = if modal.is_open(ModalKind::WorldMap) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_world_map_controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    modal: Res<ActiveModal>,
    mut map_state: ResMut<WorldMapState>,
    mut exploration: ResMut<ExplorationState>,
    dev_tools: Option<Res<DevToolsState>>,
    terrain_gen: Res<ActiveGenerator>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    player_q: Query<&Transform, With<Player>>,
    canvas_q: Query<(&ComputedNode, &UiGlobalTransform), With<WorldMapCanvas>>,
    mut cursor_text_q: Query<&mut Text, With<MapCursorInfoText>>,
) {
    if !modal.is_open(ModalKind::WorldMap) {
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let pan_speed = 90.0 * map_state.zoom;
    let mut pan_delta = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        pan_delta.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        pan_delta.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        pan_delta.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        pan_delta.x += 1.0;
    }
    if pan_delta != Vec2::ZERO {
        map_state.pan_offset_cells += pan_delta.normalize() * pan_speed * dt;
        exploration.map_dirty = true;
    }

    if keys.just_pressed(KeyCode::KeyC) {
        map_state.pan_offset_cells = Vec2::ZERO;
        exploration.map_dirty = true;
    }

    let mut zoom_changed = false;
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
        map_state.zoom = (map_state.zoom * 0.75).clamp(0.5, 4.0);
        zoom_changed = true;
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        map_state.zoom = (map_state.zoom * 1.35).clamp(0.5, 4.0);
        zoom_changed = true;
    }
    if scroll.delta.y.abs() > 0.01 {
        let factor = if scroll.delta.y > 0.0 { 0.85 } else { 1.18 };
        map_state.zoom = (map_state.zoom * factor).clamp(0.5, 4.0);
        zoom_changed = true;
    }
    if zoom_changed {
        exploration.map_dirty = true;
    }

    // Hover & click handling on the interactive fog-of-war canvas.
    let Ok(window) = window_q.single() else {
        return;
    };
    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let Ok((computed, global_tf)) = canvas_q.single() else {
        return;
    };
    let Some(phys_pos) = window.physical_cursor_position() else {
        return;
    };
    let Some(norm) = computed.normalize_point(*global_tf, phys_pos) else {
        return;
    };

    if norm.x.abs() <= 0.5 && norm.y.abs() <= 0.5 {
        let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);
        let center_cell = world_xz_to_cell(player_xz).as_vec2() + map_state.pan_offset_cells;
        let hovered_cell_f = center_cell + norm * (WORLD_MAP_TEX_SIZE as f32) * map_state.zoom;
        let hovered_world_xz = hovered_cell_f * (MAP_CELL_SIZE as f32);
        let hovered_cell = hovered_cell_f.floor().as_ivec2();

        let dev_reveal = dev_tools.as_deref().is_some_and(|d| d.enabled && d.reveal_full_map);
        let status = if let Some(cell) = exploration.explored_cells.get(&hovered_cell) {
            format!(
                "Cursor: ({:.0}, {:.0}) · {} · Y={}   |   LMB: Pin  RMB: Clear",
                hovered_world_xz.x,
                hovered_world_xz.y,
                cell.biome.name(),
                cell.height
            )
        } else if dev_reveal {
            let (h, _, b) = terrain_gen.0.map_surface_sample(
                hovered_world_xz.x.floor() as i32,
                hovered_world_xz.y.floor() as i32,
            );
            format!(
                "[DEV] Cursor: ({:.0}, {:.0}) · {} · Y={}   |   LMB: Pin  RMB: Clear",
                hovered_world_xz.x,
                hovered_world_xz.y,
                b.name(),
                h
            )
        } else {
            format!(
                "Cursor: ({:.0}, {:.0}) · Unexplored   |   LMB: Pin  RMB: Clear",
                hovered_world_xz.x, hovered_world_xz.y
            )
        };
        if let Ok(mut text) = cursor_text_q.single_mut() {
            **text = status;
        }

        if mouse.just_pressed(MouseButton::Left) {
            exploration.custom_waypoint = Some(Waypoint {
                world_xz: hovered_world_xz,
                label: format!(
                    "Waypoint ({:.0}, {:.0})",
                    hovered_world_xz.x, hovered_world_xz.y
                ),
            });
            exploration.map_dirty = true;
        } else if mouse.just_pressed(MouseButton::Right) {
            exploration.custom_waypoint = None;
            exploration.map_dirty = true;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn on_map_button_activate(
    activate: On<Activate>,
    mut commands: Commands,
    modal: Res<ActiveModal>,
    terrain_gen: Res<ActiveGenerator>,
    dev_tools: Option<Res<DevToolsState>>,
    mut map_state: ResMut<WorldMapState>,
    mut exploration: ResMut<ExplorationState>,
    player_q: Query<&Transform, With<Player>>,
    action_q: Query<&MapAction>,
) {
    if !modal.is_open(ModalKind::WorldMap) {
        return;
    }
    let Ok(&action) = action_q.get(activate.entity) else {
        return;
    };
    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);

    match action {
        MapAction::ScanNearest => {
            exploration.scan_nearest_undiscovered(player_xz, terrain_gen.0.as_ref());
        }
        MapAction::CenterPlayer => {
            map_state.pan_offset_cells = Vec2::ZERO;
            exploration.map_dirty = true;
        }
        MapAction::ClearWaypoint => {
            exploration.custom_waypoint = None;
            exploration.map_dirty = true;
        }
        MapAction::TeleportWaypoint => {
            if dev_tools.as_deref().is_some_and(|d| d.enabled)
                && let Some(wp) = &exploration.custom_waypoint
            {
                commands.trigger(TeleportPlayer {
                    target_xz: wp.world_xz,
                });
                map_state.pan_offset_cells = Vec2::ZERO;
                exploration.map_dirty = true;
            }
        }
        MapAction::ZoomIn => {
            map_state.zoom = (map_state.zoom * 0.75).clamp(0.5, 4.0);
            exploration.map_dirty = true;
        }
        MapAction::ZoomOut => {
            map_state.zoom = (map_state.zoom * 1.35).clamp(0.5, 4.0);
            exploration.map_dirty = true;
        }
        MapAction::PinLandmark(slot) => {
            if let Some(&region) = exploration.discovery_order.get(slot)
                && let Some(lm) = exploration.discovered_landmarks.get(&region).cloned()
            {
                let world_xz = Vec2::new(lm.position.x as f32 + 0.5, lm.position.z as f32 + 0.5);
                let player_cell = world_xz_to_cell(player_xz).as_vec2();
                map_state.pan_offset_cells = (world_xz / MAP_CELL_SIZE as f32) - player_cell;
                exploration.custom_waypoint = Some(Waypoint {
                    world_xz,
                    label: lm.name,
                });
                exploration.map_dirty = true;
            }
        }
    }
}

pub(super) fn update_map_button_visuals(
    modal: Res<ActiveModal>,
    mut btn_q: Query<(&MapAction, &Hovered, Has<Pressed>, &mut BackgroundColor)>,
) {
    if !modal.is_open(ModalKind::WorldMap) {
        return;
    }
    for (&action, hovered, pressed, mut bg) in &mut btn_q {
        *bg = BackgroundColor(button_bg_color(action.is_accent(), hovered.get(), pressed));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_map_textures(
    time: Res<Time>,
    modal: Res<ActiveModal>,
    map_state: Res<WorldMapState>,
    dev_tools: Option<Res<DevToolsState>>,
    terrain_gen: Res<ActiveGenerator>,
    registry: Res<BlockRegistry>,
    textures: Res<MapTextures>,
    mut images: ResMut<Assets<Image>>,
    mut exploration: ResMut<ExplorationState>,
    player_q: Query<(&Player, &Transform)>,
    mut minimap_root_q: Query<&mut Node, (With<MinimapRoot>, Without<WorldMapRoot>)>,
    mut worldmap_root_q: Query<&mut Node, (With<WorldMapRoot>, Without<MinimapRoot>)>,
    mut minimap_summary_q: Query<&mut Text, With<MinimapSummaryText>>,
) {
    let Ok((player, player_tf)) = player_q.single() else {
        return;
    };

    let map_open = modal.is_open(ModalKind::WorldMap);
    let any_open = modal.any_open();
    if let Ok(mut node) = minimap_root_q.single_mut() {
        node.display = if any_open {
            Display::None
        } else {
            Display::Flex
        };
    }
    if let Ok(mut node) = worldmap_root_q.single_mut() {
        node.display = if map_open {
            Display::Flex
        } else {
            Display::None
        };
    }

    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);
    let player_cell = world_xz_to_cell(player_xz).as_vec2();
    let pulse_phase = time.elapsed_secs() * 4.0;

    let dev_ref = dev_tools.as_deref();
    let dev_reveal = dev_ref.is_some_and(|d| d.enabled && d.reveal_full_map);

    // Re-render minimap texture every frame while visible (tiny 80x80 buffer keeps arrow crisp).
    if !any_open
        && let Some(mut img) = images.get_mut(&textures.minimap_handle)
        && let Some(data) = img.data.as_mut()
    {
        render_map_buffer(
            data,
            MINIMAP_TEX_SIZE,
            player_cell,
            0.55,
            &exploration,
            player_xz,
            player.yaw,
            pulse_phase,
            dev_ref,
            if dev_reveal {
                Some((terrain_gen.0.as_ref(), &registry))
            } else {
                None
            },
        );
    }

    // Re-render fullscreen World Map texture when dirty or when scanning pulse animates.
    let should_redraw_world =
        map_open && (exploration.map_dirty || exploration.scanned_signal.is_some());
    if should_redraw_world
        && let Some(mut img) = images.get_mut(&textures.worldmap_handle)
        && let Some(data) = img.data.as_mut()
    {
        let center = player_cell + map_state.pan_offset_cells;
        render_map_buffer(
            data,
            WORLD_MAP_TEX_SIZE,
            center,
            map_state.zoom,
            &exploration,
            player_xz,
            player.yaw,
            pulse_phase,
            dev_ref,
            if dev_reveal {
                Some((terrain_gen.0.as_ref(), &registry))
            } else {
                None
            },
        );
        exploration.map_dirty = false;
    }

    // Update minimap summary text.
    let biomes_found = exploration.discovered_biomes.len();
    let pois_found = exploration.discovered_landmarks.len();
    if let Ok(mut text) = minimap_summary_q.single_mut() {
        **text = format!(
            "Biomes {biomes_found}/{} · POIs {pois_found}",
            Biome::ALL.len()
        );
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_compass_bar(
    exploration: Res<ExplorationState>,
    player_q: Query<(&Player, &Transform)>,
    mut compass_sub_q: Query<&mut Text, (With<CompassSubText>, Without<CompassMarkerDist>)>,
    mut cardinal_q: Query<(&CompassCardinal, &mut Node), Without<CompassMarker>>,
    mut marker_q: Query<(&CompassMarker, &mut Node, &Children), Without<CompassCardinal>>,
    mut dist_text_q: Query<&mut Text, (With<CompassMarkerDist>, Without<CompassSubText>)>,
) {
    let Ok((player, player_tf)) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);

    // Update compass cardinal labels.
    for (card, mut node) in &mut cardinal_q {
        let bearing = relative_bearing(player.yaw, card.world_dir_xz);
        if bearing.abs() <= COMPASS_FOV_RAD {
            let x =
                COMPASS_HALF_WIDTH_PX + (bearing / COMPASS_FOV_RAD) * (COMPASS_HALF_WIDTH_PX - 16.0);
            node.left = Val::Px(x - 12.0);
            node.display = Display::Flex;
        } else {
            node.display = Display::None;
        }
    }

    // Gather up to 3 closest discovered landmarks within 300 blocks for the compass.
    let mut nearby_lms: Vec<(f32, Vec2)> = exploration
        .discovered_landmarks
        .values()
        .filter_map(|lm| {
            let pos = Vec2::new(lm.position.x as f32 + 0.5, lm.position.z as f32 + 0.5);
            let dist = pos.distance(player_xz);
            (dist <= 300.0).then_some((dist, pos))
        })
        .collect();
    nearby_lms.sort_by(|a, b| a.0.total_cmp(&b.0));

    for (marker, mut node, children) in &mut marker_q {
        let target: Option<(Vec2, f32)> = match marker {
            CompassMarker::Waypoint => exploration
                .custom_waypoint
                .as_ref()
                .map(|wp| (wp.world_xz, wp.world_xz.distance(player_xz))),
            CompassMarker::Scan => exploration.scanned_signal.as_ref().map(|sig| {
                let p = Vec2::new(
                    sig.landmark.position.x as f32 + 0.5,
                    sig.landmark.position.z as f32 + 0.5,
                );
                (p, p.distance(player_xz))
            }),
            CompassMarker::Landmark(idx) => nearby_lms.get(*idx).map(|&(d, p)| (p, d)),
        };

        if let Some((target_xz, dist)) = target {
            let bearing = relative_bearing(player.yaw, target_xz - player_xz);
            let clamped = bearing.clamp(-COMPASS_FOV_RAD, COMPASS_FOV_RAD);
            let x =
                COMPASS_HALF_WIDTH_PX + (clamped / COMPASS_FOV_RAD) * (COMPASS_HALF_WIDTH_PX - 18.0);
            node.left = Val::Px(x - 16.0);
            node.display = Display::Flex;
            for child in children.iter() {
                if let Ok(mut dt) = dist_text_q.get_mut(child) {
                    **dt = format!("{:.0}m", dist);
                }
            }
        } else {
            node.display = Display::None;
        }
    }

    // Compass sub-bar text (biome + nearest navigation note).
    if let Ok(mut sub) = compass_sub_q.single_mut() {
        let mut line = exploration.current_biome.name().to_string();
        if let Some(wp) = &exploration.custom_waypoint {
            let delta = wp.world_xz - player_xz;
            line.push_str(&format!(
                "  ·  ◆ {:.0}m {}",
                delta.length(),
                cardinal_label_for_delta(delta)
            ));
        } else if let Some(sig) = &exploration.scanned_signal {
            let target = Vec2::new(
                sig.landmark.position.x as f32 + 0.5,
                sig.landmark.position.z as f32 + 0.5,
            );
            let delta = target - player_xz;
            line.push_str(&format!(
                "  ·  ? {:.0}m {}",
                delta.length(),
                cardinal_label_for_delta(delta)
            ));
        }
        **sub = line;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_discovery_toast_and_sidebar(
    modal: Res<ActiveModal>,
    exploration: Res<ExplorationState>,
    dev_tools: Option<Res<DevToolsState>>,
    player_q: Query<&Transform, With<Player>>,
    mut toast_root_q: Query<(&mut Node, &Children), (With<DiscoveryToastRoot>, Without<MapAction>)>,
    mut toast_card_q: Query<&mut BorderColor>,
    mut toast_cat_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<ToastCategoryText>,
            Without<ToastTitleText>,
            Without<ToastSubtitleText>,
            Without<MapStatsText>,
            Without<BiomeChecklistText>,
            Without<LandmarkSlotText>,
        ),
    >,
    mut toast_title_q: Query<
        &mut Text,
        (
            With<ToastTitleText>,
            Without<ToastCategoryText>,
            Without<ToastSubtitleText>,
            Without<MapStatsText>,
            Without<BiomeChecklistText>,
            Without<LandmarkSlotText>,
        ),
    >,
    mut toast_sub_q: Query<
        &mut Text,
        (
            With<ToastSubtitleText>,
            Without<ToastCategoryText>,
            Without<ToastTitleText>,
            Without<MapStatsText>,
            Without<BiomeChecklistText>,
            Without<LandmarkSlotText>,
        ),
    >,
    mut map_stats_q: Query<
        &mut Text,
        (
            With<MapStatsText>,
            Without<ToastCategoryText>,
            Without<ToastTitleText>,
            Without<ToastSubtitleText>,
            Without<BiomeChecklistText>,
            Without<LandmarkSlotText>,
        ),
    >,
    mut biome_swatch_q: Query<(&BiomeChecklistSwatch, &mut BackgroundColor)>,
    mut biome_text_q: Query<
        (&BiomeChecklistText, &mut Text, &mut TextColor),
        (
            Without<ToastCategoryText>,
            Without<ToastTitleText>,
            Without<ToastSubtitleText>,
            Without<MapStatsText>,
            Without<LandmarkSlotText>,
        ),
    >,
    mut lm_btn_q: Query<(&MapAction, &mut Node), Without<DiscoveryToastRoot>>,
    mut lm_text_q: Query<
        (&LandmarkSlotText, &mut Text),
        (
            Without<ToastCategoryText>,
            Without<ToastTitleText>,
            Without<ToastSubtitleText>,
            Without<MapStatsText>,
            Without<BiomeChecklistText>,
        ),
    >,
) {
    // Discovery toast banner.
    if let Ok((mut root_node, children)) = toast_root_q.single_mut() {
        if let Some(toast) = &exploration.active_toast {
            root_node.display = Display::Flex;
            for child in children.iter() {
                if let Ok(mut border) = toast_card_q.get_mut(child) {
                    *border = BorderColor::all(toast.accent);
                }
            }
            if let Ok((mut cat_text, mut cat_color)) = toast_cat_q.single_mut() {
                **cat_text = toast.category.to_string();
                cat_color.0 = toast.accent;
            }
            if let Ok(mut title_text) = toast_title_q.single_mut() {
                **title_text = toast.title.clone();
            }
            if let Ok(mut sub_text) = toast_sub_q.single_mut() {
                **sub_text = toast.subtitle.clone();
            }
        } else {
            root_node.display = Display::None;
        }
    }

    if !modal.is_open(ModalKind::WorldMap) {
        return;
    }

    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);
    let biomes_found = exploration.discovered_biomes.len();
    let pois_found = exploration.discovered_landmarks.len();

    if let Ok(mut stats) = map_stats_q.single_mut() {
        let area_m2 = exploration.explored_cells.len() * (MAP_CELL_SIZE * MAP_CELL_SIZE) as usize;
        **stats = format!(
            "Explored: {} m² ({} cells)\nBiomes: {biomes_found}/{}  |  Landmarks: {pois_found}",
            area_m2,
            exploration.explored_cells.len(),
            Biome::ALL.len(),
        );
    }

    for (sw, mut bg) in &mut biome_swatch_q {
        bg.0 = if exploration.discovered_biomes.contains(&sw.0) {
            sw.0.accent_color()
        } else {
            Color::srgb(0.14, 0.17, 0.23)
        };
    }
    for (bt, mut text, mut color) in &mut biome_text_q {
        if exploration.discovered_biomes.contains(&bt.0) {
            **text = bt.0.name().to_string();
            color.0 = Color::srgb(0.92, 0.96, 1.0);
        } else {
            **text = "???".to_string();
            color.0 = Color::srgb(0.50, 0.56, 0.66);
        }
    }

    let dev_enabled = dev_tools.as_deref().is_some_and(|d| d.enabled);
    for (action, mut node) in &mut lm_btn_q {
        match *action {
            MapAction::PinLandmark(slot) => {
                if let Some(&region) = exploration.discovery_order.get(slot)
                    && exploration.discovered_landmarks.contains_key(&region)
                {
                    node.display = Display::Flex;
                } else {
                    node.display = Display::None;
                }
            }
            MapAction::TeleportWaypoint => {
                node.display = if dev_enabled && exploration.custom_waypoint.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
            }
            _ => {}
        }
    }
    for (slot_marker, mut txt) in &mut lm_text_q {
        if let Some(&region) = exploration.discovery_order.get(slot_marker.0)
            && let Some(lm) = exploration.discovered_landmarks.get(&region)
        {
            let dist = Vec2::new(lm.position.x as f32 + 0.5, lm.position.z as f32 + 0.5)
                .distance(player_xz);
            **txt = format!("★ {} ({:.0}m)", lm.name, dist);
        }
    }
}
