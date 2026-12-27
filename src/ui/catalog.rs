//! Data-driven Material & Block Catalog table with category filtering, smooth scrolling,
//! isometric 3D row icons, and an animated rotating 3D schematic preview stage.
//!
//! Dynamically reads all non-air blocks from [`BlockRegistry`] so any block registered
//! now or in the future automatically appears in the table under its [`BlockCategory`].

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::{Pressed, ScrollPosition};
use bevy::ui_widgets::{Activate, Button as UiButton};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::blocks::textures::{BlockTextureAtlas, TILE_SIZE};
use crate::blocks::{BlockCategory, BlockDefinition, BlockId, BlockRegistry, PlayerHotbar};
use crate::exploration::WorldMapState;
use crate::player::{CursorLockState, Player};
use crate::settings_panel::SettingsPanelState;

const PANEL_BG: Color = Color::srgba(0.05, 0.07, 0.11, 0.93);
const ROW_NORMAL: Color = Color::srgba(0.10, 0.14, 0.21, 0.92);
const ROW_HOVER: Color = Color::srgba(0.19, 0.27, 0.40, 0.98);
const ROW_PREVIEWED: Color = Color::srgba(0.16, 0.24, 0.36, 0.96);
const ROW_PRESS: Color = Color::srgba(0.28, 0.39, 0.56, 1.0);
const ROW_EQUIPPED: Color = Color::srgba(0.13, 0.28, 0.22, 0.95);
const TAB_NORMAL: Color = Color::srgba(0.14, 0.18, 0.26, 0.95);
const TAB_ACTIVE: Color = Color::srgba(0.21, 0.44, 0.65, 1.0);
const TAB_HOVER: Color = Color::srgba(0.23, 0.30, 0.43, 0.98);
const BTN_ACCENT: Color = Color::srgba(0.17, 0.48, 0.31, 0.96);
const BTN_ACCENT_HOVER: Color = Color::srgba(0.24, 0.60, 0.39, 1.0);

const SCHEMATIC_TEX_SIZE: usize = 88;
const SCHEMATIC_DISPLAY_PX: f32 = 176.0;
const ROW_ICON_TEX_SIZE: usize = 32;

/// Dynamic preview textures backing the animated 3D schematic and Top/Side/Bottom face tiles.
#[derive(Resource, Clone)]
pub(super) struct CatalogPreviewTextures {
    pub schematic_3d: Handle<Image>,
    pub face_top: Handle<Image>,
    pub face_side: Handle<Image>,
    pub face_bottom: Handle<Image>,
}

/// Tracks whether the Material Catalog modal (`B`) is open, filter state, and previewed block.
#[derive(Resource, Debug)]
pub struct MaterialCatalogState {
    pub open: bool,
    /// `None` shows all categories; `Some(cat)` filters the table to that category.
    pub selected_category: Option<BlockCategory>,
    /// Block currently showcased in the animated 3D schematic panel.
    pub preview_block: BlockId,
    /// Last block whose Top/Side/Bottom orthographic face textures were uploaded.
    pub last_ortho_block: Option<BlockId>,
    /// Tracks the last [`BlockRegistry`] length synced into the table so future additions auto-appear.
    pub synced_registry_len: usize,
    /// Set to true when changing category so the list resets to the top.
    pub reset_scroll: bool,
}

impl Default for MaterialCatalogState {
    fn default() -> Self {
        Self {
            open: false,
            selected_category: None,
            preview_block: BlockId::GRASS,
            last_ortho_block: None,
            synced_registry_len: 0,
            reset_scroll: false,
        }
    }
}

#[derive(Component)]
pub(super) struct CatalogRoot;

#[derive(Component)]
pub(super) struct CatalogTitleText;

#[derive(Component)]
pub(super) struct CatalogActiveSlotText;

#[derive(Component)]
pub(super) struct CatalogTableBody;

#[derive(Component)]
pub(super) struct CatalogScrollbarThumb;

#[derive(Component, Copy, Clone, Debug)]
pub(super) enum CatalogAction {
    SelectCategory(Option<BlockCategory>),
    EquipBlock(BlockId),
    EquipPreviewed,
}

#[derive(Component, Copy, Clone)]
pub(super) struct CatalogTabLabel(Option<BlockCategory>);

#[derive(Component, Copy, Clone)]
pub(super) struct CatalogRowMarker {
    pub category: BlockCategory,
}

#[derive(Component, Copy, Clone)]
pub(super) struct CatalogRowStatusText(BlockId);

#[derive(Component)]
pub(super) struct PreviewNameText;

#[derive(Component)]
pub(super) struct PreviewMetaText;

#[derive(Component)]
pub(super) struct PreviewPropsText;

fn create_nearest_rgba_image(size: usize, fill: [u8; 4]) -> Image {
    let mut img = Image::new_fill(
        Extent3d {
            width: size as u32,
            height: size as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &fill,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::nearest();
    img
}

pub(super) fn setup_material_catalog(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let schematic_3d = images.add(create_nearest_rgba_image(
        SCHEMATIC_TEX_SIZE,
        [12, 17, 27, 255],
    ));
    let face_top = images.add(create_nearest_rgba_image(TILE_SIZE, [20, 26, 38, 255]));
    let face_side = images.add(create_nearest_rgba_image(TILE_SIZE, [20, 26, 38, 255]));
    let face_bottom = images.add(create_nearest_rgba_image(TILE_SIZE, [20, 26, 38, 255]));

    commands.insert_resource(CatalogPreviewTextures {
        schematic_3d: schematic_3d.clone(),
        face_top: face_top.clone(),
        face_side: face_side.clone(),
        face_bottom: face_bottom.clone(),
    });

    commands
        .spawn((
            CatalogRoot,
            GlobalZIndex(22),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.015, 0.024, 0.04, 0.76)),
        ))
        .with_children(|backdrop| {
            backdrop
                .spawn((
                    Node {
                        width: Val::Px(890.0),
                        height: Val::Px(610.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.45, 0.60, 0.80, 0.60)),
                    BackgroundColor(PANEL_BG),
                ))
                .with_children(|modal| {
                    // Header row.
                    modal
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|hdr| {
                            hdr.spawn((
                                CatalogTitleText,
                                Text::new("Materials & Blocks Catalog"),
                                TextFont {
                                    font_size: FontSize::Px(16.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                            hdr.spawn((
                                CatalogActiveSlotText,
                                Text::new("Active Slot: [1] Grass"),
                                TextFont {
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.68, 0.88, 1.0)),
                            ));
                        });

                    // Category filter tabs ("All" + every BlockCategory::ALL).
                    modal
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|tabs| {
                            spawn_category_tab(tabs, None, "All");
                            for cat in BlockCategory::ALL {
                                spawn_category_tab(tabs, Some(cat), cat.label());
                            }
                        });

                    // Main split content: Left scrollable table + Right animated 3D schematic showcase.
                    modal
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            column_gap: Val::Px(12.0),
                            ..default()
                        })
                        .with_children(|body_row| {
                            // --- Left Column: Scrollable Material Table ---
                            body_row
                                .spawn(Node {
                                    flex_grow: 1.0,
                                    min_width: Val::Px(0.0),
                                    height: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(4.0),
                                    ..default()
                                })
                                .with_children(|left| {
                                    // Table column header.
                                    left.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Px(24.0),
                                            padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                                            align_items: AlignItems::Center,
                                            column_gap: Val::Px(8.0),
                                            border: UiRect::bottom(Val::Px(1.0)),
                                            ..default()
                                        },
                                        BorderColor::all(Color::srgba(0.45, 0.58, 0.78, 0.45)),
                                        BackgroundColor(Color::srgba(0.08, 0.11, 0.17, 0.90)),
                                    ))
                                    .with_children(|cols| {
                                        spawn_col_hdr(cols, "3D", 38.0);
                                        spawn_col_hdr(cols, "Material", 132.0);
                                        spawn_col_hdr(cols, "Category", 104.0);
                                        spawn_col_hdr(cols, "Properties", 174.0);
                                        spawn_col_hdr(cols, "Hotbar", 96.0);
                                    });

                                    // Scrollable list + visual scrollbar track side by side.
                                    left.spawn(Node {
                                        width: Val::Percent(100.0),
                                        flex_grow: 1.0,
                                        min_height: Val::Px(0.0),
                                        column_gap: Val::Px(6.0),
                                        ..default()
                                    })
                                    .with_children(|scroll_wrap| {
                                        scroll_wrap.spawn((
                                            CatalogTableBody,
                                            ScrollPosition::default(),
                                            Node {
                                                flex_grow: 1.0,
                                                height: Val::Percent(100.0),
                                                flex_direction: FlexDirection::Column,
                                                row_gap: Val::Px(4.0),
                                                overflow: Overflow::scroll_y(),
                                                ..default()
                                            },
                                        ));

                                        // Visual vertical scrollbar track + thumb.
                                        scroll_wrap
                                            .spawn((
                                                Node {
                                                    width: Val::Px(8.0),
                                                    height: Val::Percent(100.0),
                                                    border: UiRect::all(Val::Px(1.0)),
                                                    ..default()
                                                },
                                                BorderColor::all(Color::srgba(
                                                    0.32, 0.44, 0.62, 0.40,
                                                )),
                                                BackgroundColor(Color::srgba(
                                                    0.04, 0.06, 0.10, 0.90,
                                                )),
                                            ))
                                            .with_children(|track| {
                                                track.spawn((
                                                    CatalogScrollbarThumb,
                                                    Node {
                                                        position_type: PositionType::Absolute,
                                                        top: Val::Percent(0.0),
                                                        left: Val::Px(0.0),
                                                        width: Val::Percent(100.0),
                                                        height: Val::Percent(40.0),
                                                        ..default()
                                                    },
                                                    BackgroundColor(Color::srgba(
                                                        0.44, 0.66, 0.92, 0.85,
                                                    )),
                                                ));
                                            });
                                    });
                                });

                            // --- Right Column: Animated 3D Schematic Preview ---
                            body_row
                                .spawn((
                                    Node {
                                        width: Val::Px(246.0),
                                        height: Val::Percent(100.0),
                                        padding: UiRect::all(Val::Px(10.0)),
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        row_gap: Val::Px(8.0),
                                        border: UiRect::all(Val::Px(1.0)),
                                        ..default()
                                    },
                                    BorderColor::all(Color::srgba(0.42, 0.60, 0.84, 0.50)),
                                    BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.92)),
                                ))
                                .with_children(|side| {
                                    side.spawn((
                                        Text::new("3D SCHEMATIC PREVIEW"),
                                        TextFont {
                                            font_size: FontSize::Px(10.5),
                                            ..default()
                                        },
                                        TextColor(Color::srgb(0.62, 0.82, 1.0)),
                                    ));

                                    // Animated rotating 3D voxel viewport.
                                    side.spawn((
                                        ImageNode::new(schematic_3d),
                                        Node {
                                            width: Val::Px(SCHEMATIC_DISPLAY_PX),
                                            height: Val::Px(SCHEMATIC_DISPLAY_PX),
                                            border: UiRect::all(Val::Px(1.0)),
                                            ..default()
                                        },
                                        BorderColor::all(Color::srgba(0.45, 0.68, 0.94, 0.60)),
                                    ));

                                    side.spawn((
                                        PreviewNameText,
                                        Text::new("Grass"),
                                        TextFont {
                                            font_size: FontSize::Px(15.0),
                                            ..default()
                                        },
                                        TextColor(Color::WHITE),
                                    ));
                                    side.spawn((
                                        PreviewMetaText,
                                        Text::new("Terrain · ID #1"),
                                        TextFont {
                                            font_size: FontSize::Px(11.0),
                                            ..default()
                                        },
                                        TextColor(Color::srgb(0.66, 0.82, 0.98)),
                                    ));

                                    // Orthographic Top / Side / Bottom texture breakdown.
                                    side.spawn(Node {
                                        width: Val::Percent(100.0),
                                        justify_content: JustifyContent::SpaceEvenly,
                                        margin: UiRect::top(Val::Px(4.0)),
                                        ..default()
                                    })
                                    .with_children(|faces| {
                                        spawn_ortho_face_tile(faces, "TOP", face_top);
                                        spawn_ortho_face_tile(faces, "SIDE", face_side);
                                        spawn_ortho_face_tile(faces, "BOTTOM", face_bottom);
                                    });

                                    side.spawn((
                                        PreviewPropsText,
                                        Text::new("Solid · Opaque · Breakable"),
                                        TextFont {
                                            font_size: FontSize::Px(10.5),
                                            ..default()
                                        },
                                        TextColor(Color::srgb(0.76, 0.84, 0.92)),
                                    ));

                                    // Quick equip button for the currently previewed material.
                                    side.spawn((
                                        UiButton,
                                        Hovered::default(),
                                        CatalogAction::EquipPreviewed,
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Px(28.0),
                                            margin: UiRect::top(Val::Auto),
                                            justify_content: JustifyContent::Center,
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                        BackgroundColor(BTN_ACCENT),
                                    ))
                                    .with_children(|btn| {
                                        btn.spawn((
                                            Text::new("Equip to Active Slot"),
                                            TextFont {
                                                font_size: FontSize::Px(11.5),
                                                ..default()
                                            },
                                            TextColor(Color::WHITE),
                                        ));
                                    });
                                });
                        });

                    // Dedicated keyboard shortcut helper bar for the Material Catalog screen.
                    modal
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
                            super::spawn_key_helper_grid(
                                bar,
                                &[
                                    ("B / Esc", "Close"),
                                    ("Hover Row", "3D Preview"),
                                    ("Click Row", "Equip to Slot"),
                                    ("1-9", "Switch Slot"),
                                    ("Scroll / Up / Down", "Scroll List"),
                                ],
                            );
                        });
                });
        });
}

fn spawn_ortho_face_tile(parent: &mut ChildSpawnerCommands, label: &str, handle: Handle<Image>) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(3.0),
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                ImageNode::new(handle),
                Node {
                    width: Val::Px(46.0),
                    height: Val::Px(46.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.48, 0.64, 0.84, 0.55)),
            ));
            col.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.78, 0.90)),
            ));
        });
}

fn spawn_category_tab(
    parent: &mut ChildSpawnerCommands,
    category: Option<BlockCategory>,
    label: &str,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            CatalogAction::SelectCategory(category),
            Node {
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(Color::srgba(0.48, 0.62, 0.82, 0.45)),
            BackgroundColor(if category.is_none() {
                TAB_ACTIVE
            } else {
                TAB_NORMAL
            }),
        ))
        .with_children(|btn| {
            btn.spawn((
                CatalogTabLabel(category),
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn spawn_col_hdr(parent: &mut ChildSpawnerCommands, title: &str, width: f32) {
    parent.spawn((
        Text::new(title),
        TextFont {
            font_size: FontSize::Px(10.5),
            ..default()
        },
        TextColor(Color::srgb(0.62, 0.80, 1.0)),
        Node {
            width: Val::Px(width),
            ..default()
        },
    ));
}

fn spawn_material_row(
    parent: &mut ChildSpawnerCommands,
    def: &BlockDefinition,
    icon_handle: Handle<Image>,
) {
    let props = format!(
        "{} · {} · {}",
        if def.is_solid { "Solid" } else { "Liquid" },
        if def.is_transparent {
            "Transp."
        } else {
            "Opaque"
        },
        if def.is_breakable { "Break" } else { "Fixed" },
    );

    parent
        .spawn((
            UiButton,
            Hovered::default(),
            CatalogAction::EquipBlock(def.id),
            CatalogRowMarker {
                category: def.category,
            },
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(40.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.32, 0.42, 0.58, 0.35)),
            BackgroundColor(ROW_NORMAL),
        ))
        .with_children(|row| {
            // Textured 3D isometric cube icon.
            row.spawn((
                ImageNode::new(icon_handle),
                Node {
                    width: Val::Px(32.0),
                    height: Val::Px(32.0),
                    margin: UiRect::right(Val::Px(6.0)),
                    ..default()
                },
            ));

            // Name.
            row.spawn((
                Text::new(def.name),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                Node {
                    width: Val::Px(132.0),
                    ..default()
                },
            ));

            // Category tag.
            row.spawn(Node {
                width: Val::Px(104.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|cat_wrap| {
                cat_wrap
                    .spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor::all(def.category.accent_color().with_alpha(0.55)),
                        BackgroundColor(Color::srgba(0.08, 0.11, 0.16, 0.85)),
                    ))
                    .with_children(|pill| {
                        pill.spawn((
                            Text::new(def.category.label()),
                            TextFont {
                                font_size: FontSize::Px(9.5),
                                ..default()
                            },
                            TextColor(def.category.accent_color()),
                        ));
                    });
            });

            // Properties summary.
            row.spawn((
                Text::new(props),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.76, 0.82, 0.90)),
                Node {
                    width: Val::Px(174.0),
                    ..default()
                },
            ));

            // Equip status.
            row.spawn((
                CatalogRowStatusText(def.id),
                Text::new("Equip"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.80, 0.96)),
                Node {
                    width: Val::Px(96.0),
                    ..default()
                },
            ));
        });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn toggle_material_catalog(
    keys: Res<ButtonInput<KeyCode>>,
    hotbar: Res<PlayerHotbar>,
    player_q: Query<&Player>,
    mut catalog_state: ResMut<MaterialCatalogState>,
    mut map_state: Option<ResMut<WorldMapState>>,
    mut panel_state: Option<ResMut<SettingsPanelState>>,
    mut lock_state: ResMut<CursorLockState>,
    mut root_q: Query<&mut Node, With<CatalogRoot>>,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let toggle_b = keys.just_pressed(KeyCode::KeyB);
    let close_esc = keys.just_pressed(KeyCode::Escape) && catalog_state.open && !lock_state.locked;

    if toggle_b || close_esc {
        let next_open = if close_esc {
            false
        } else {
            !catalog_state.open
        };
        catalog_state.open = next_open;

        if next_open {
            if let Ok(player) = player_q.single() {
                catalog_state.preview_block = hotbar.get(player.selected_slot);
            }
            if let Some(map) = map_state.as_mut() {
                map.open = false;
            }
            if let Some(panel) = panel_state.as_mut() {
                panel.open = false;
            }
            lock_state.locked = false;
            lock_state.just_locked = false;
            if let Ok(mut cursor) = cursor_q.single_mut() {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            }
        }
    }

    if let Ok(mut node) = root_q.single_mut() {
        let target = if catalog_state.open {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
    }
}

/// Rebuilds the catalog table automatically whenever [`BlockRegistry`] gains new entries.
pub(super) fn sync_catalog_rows_from_registry(
    mut commands: Commands,
    registry: Res<BlockRegistry>,
    atlas: Res<BlockTextureAtlas>,
    mut images: ResMut<Assets<Image>>,
    mut catalog_state: ResMut<MaterialCatalogState>,
    body_q: Query<(Entity, Option<&Children>), With<CatalogTableBody>>,
) {
    if catalog_state.synced_registry_len == registry.len() {
        return;
    }
    let Ok((body_entity, existing_children)) = body_q.single() else {
        return;
    };

    if let Some(children) = existing_children {
        for child in children.iter() {
            commands.entity(child).despawn();
        }
    }

    // Pre-generate crisp isometric 3D icons for every registered material.
    let icons: Vec<(&BlockDefinition, Handle<Image>)> = registry
        .all_materials()
        .map(|def| {
            let img = atlas.create_isometric_icon(def, ROW_ICON_TEX_SIZE);
            (def, images.add(img))
        })
        .collect();

    commands.entity(body_entity).with_children(|body| {
        for (def, icon_handle) in icons {
            spawn_material_row(body, def, icon_handle);
        }
    });

    catalog_state.synced_registry_len = registry.len();
}

/// Drives smooth mouse-wheel and keyboard scrolling on `CatalogTableBody` + scrollbar thumb.
pub(super) fn scroll_material_catalog(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    mut catalog_state: ResMut<MaterialCatalogState>,
    mut body_q: Query<(&mut ScrollPosition, &ComputedNode), With<CatalogTableBody>>,
    mut thumb_q: Query<&mut Node, With<CatalogScrollbarThumb>>,
) {
    if !catalog_state.open {
        return;
    }
    let Ok((mut scroll_pos, computed)) = body_q.single_mut() else {
        return;
    };

    if catalog_state.reset_scroll {
        scroll_pos.y = 0.0;
        catalog_state.reset_scroll = false;
    }

    let inv_scale = computed.inverse_scale_factor();
    let visible_h = computed.size().y * inv_scale;
    let content_h = computed.content_size().y * inv_scale;
    let max_scroll = (content_h - visible_h).max(0.0);

    let mut delta_y = match scroll.unit {
        MouseScrollUnit::Line => -scroll.delta.y * 36.0,
        MouseScrollUnit::Pixel => -scroll.delta.y,
    };

    let dt = time.delta_secs().min(0.05);
    if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) {
        delta_y += 280.0 * dt;
    }
    if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) {
        delta_y -= 280.0 * dt;
    }
    if keys.just_pressed(KeyCode::PageDown) {
        delta_y += visible_h * 0.8;
    }
    if keys.just_pressed(KeyCode::PageUp) {
        delta_y -= visible_h * 0.8;
    }

    scroll_pos.y = (scroll_pos.y + delta_y).clamp(0.0, max_scroll);

    // Sync scrollbar thumb height and vertical offset.
    if let Ok(mut thumb) = thumb_q.single_mut() {
        if content_h <= visible_h + 1.0 || content_h <= 0.0 {
            thumb.height = Val::Percent(100.0);
            thumb.top = Val::Percent(0.0);
        } else {
            let ratio = (visible_h / content_h).clamp(0.12, 1.0);
            let frac = (scroll_pos.y / max_scroll).clamp(0.0, 1.0);
            let top_pct = frac * (1.0 - ratio) * 100.0;
            thumb.height = Val::Percent(ratio * 100.0);
            thumb.top = Val::Percent(top_pct);
        }
    }
}

pub(super) fn on_catalog_action(
    activate: On<Activate>,
    mut catalog_state: ResMut<MaterialCatalogState>,
    mut hotbar: ResMut<PlayerHotbar>,
    mut player_q: Query<&mut Player>,
    action_q: Query<&CatalogAction>,
) {
    if !catalog_state.open {
        return;
    }
    let Ok(&action) = action_q.get(activate.entity) else {
        return;
    };

    match action {
        CatalogAction::SelectCategory(cat) => {
            catalog_state.selected_category = cat;
            catalog_state.reset_scroll = true;
        }
        CatalogAction::EquipBlock(block_id) => {
            catalog_state.preview_block = block_id;
            if let Ok(mut player) = player_q.single_mut() {
                let slot = hotbar.equip_or_select(player.selected_slot, block_id);
                player.selected_slot = slot;
            }
        }
        CatalogAction::EquipPreviewed => {
            let block_id = catalog_state.preview_block;
            if let Ok(mut player) = player_q.single_mut() {
                let slot = hotbar.equip_or_select(player.selected_slot, block_id);
                player.selected_slot = slot;
            }
        }
    }
}

/// Animates the rotating 3D schematic cube and updates Top/Side/Bottom orthographic tiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_catalog_schematic_preview(
    time: Res<Time>,
    registry: Res<BlockRegistry>,
    atlas: Res<BlockTextureAtlas>,
    previews: Res<CatalogPreviewTextures>,
    mut images: ResMut<Assets<Image>>,
    mut catalog_state: ResMut<MaterialCatalogState>,
    mut name_q: Query<
        &mut Text,
        (
            With<PreviewNameText>,
            Without<PreviewMetaText>,
            Without<PreviewPropsText>,
        ),
    >,
    mut meta_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<PreviewMetaText>,
            Without<PreviewNameText>,
            Without<PreviewPropsText>,
        ),
    >,
    mut props_q: Query<
        &mut Text,
        (
            With<PreviewPropsText>,
            Without<PreviewNameText>,
            Without<PreviewMetaText>,
        ),
    >,
) {
    if !catalog_state.open {
        return;
    }

    let block_id = catalog_state.preview_block;
    let def = registry.get(block_id);
    let t = time.elapsed_secs();

    // Smooth turntable spin + gentle pitch sway + vertical floating bob.
    let yaw = t * 0.95;
    let pitch = 0.46 + (t * 1.1).sin() * 0.08;
    let bob = (t * 2.3).sin() * 0.08;

    if let Some(mut img) = images.get_mut(&previews.schematic_3d)
        && let Some(data) = img.data.as_mut()
    {
        atlas.render_rotating_schematic(
            data,
            SCHEMATIC_TEX_SIZE,
            def,
            yaw,
            pitch,
            bob,
            t,
            true,
        );
    }

    // Refresh Top / Side / Bottom orthographic tiles only when the previewed block changes.
    if catalog_state.last_ortho_block != Some(block_id) {
        if let Some(mut img) = images.get_mut(&previews.face_top)
            && let Some(data) = img.data.as_mut()
        {
            atlas.render_orthographic_face(data, def, IVec3::Y);
        }
        if let Some(mut img) = images.get_mut(&previews.face_side)
            && let Some(data) = img.data.as_mut()
        {
            atlas.render_orthographic_face(data, def, IVec3::X);
        }
        if let Some(mut img) = images.get_mut(&previews.face_bottom)
            && let Some(data) = img.data.as_mut()
        {
            atlas.render_orthographic_face(data, def, IVec3::NEG_Y);
        }
        catalog_state.last_ortho_block = Some(block_id);
    }

    if let Ok(mut name) = name_q.single_mut() {
        **name = def.name.to_string();
    }
    if let Ok((mut meta, mut color)) = meta_q.single_mut() {
        **meta = format!("{} · ID #{}", def.category.label(), def.id.0);
        color.0 = def.category.accent_color();
    }
    if let Ok(mut props) = props_q.single_mut() {
        **props = format!(
            "{} · {} · {}",
            if def.is_solid { "Solid" } else { "Liquid" },
            if def.is_transparent {
                "Transparent"
            } else {
                "Opaque"
            },
            if def.is_breakable {
                "Breakable"
            } else {
                "Unbreakable"
            },
        );
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_catalog_ui(
    mut catalog_state: ResMut<MaterialCatalogState>,
    registry: Res<BlockRegistry>,
    hotbar: Res<PlayerHotbar>,
    player_q: Query<&Player>,
    mut title_q: Query<
        &mut Text,
        (
            With<CatalogTitleText>,
            Without<CatalogActiveSlotText>,
            Without<CatalogTabLabel>,
            Without<CatalogRowStatusText>,
        ),
    >,
    mut slot_q: Query<
        &mut Text,
        (
            With<CatalogActiveSlotText>,
            Without<CatalogTitleText>,
            Without<CatalogTabLabel>,
            Without<CatalogRowStatusText>,
        ),
    >,
    mut tab_label_q: Query<
        (&CatalogTabLabel, &mut Text),
        (
            Without<CatalogTitleText>,
            Without<CatalogActiveSlotText>,
            Without<CatalogRowStatusText>,
        ),
    >,
    mut row_q: Query<(&CatalogRowMarker, &mut Node)>,
    mut row_status_q: Query<
        (&CatalogRowStatusText, &mut Text, &mut TextColor),
        (
            Without<CatalogTitleText>,
            Without<CatalogActiveSlotText>,
            Without<CatalogTabLabel>,
        ),
    >,
    mut btn_q: Query<(&CatalogAction, &Hovered, Has<Pressed>, &mut BackgroundColor)>,
) {
    if !catalog_state.open {
        return;
    }

    let total_materials = registry.all_materials().count();
    if let Ok(mut title) = title_q.single_mut() {
        **title = format!("Materials & Blocks Catalog ({total_materials})");
    }

    if let Ok(player) = player_q.single()
        && let Ok(mut slot_txt) = slot_q.single_mut()
    {
        let block = hotbar.get(player.selected_slot);
        let name = registry.get(block).name;
        **slot_txt = format!("Active Slot: [{}] {name}", player.selected_slot + 1);
    }

    // Update category tab counts dynamically from BlockRegistry.
    for (tab, mut txt) in &mut tab_label_q {
        match tab.0 {
            None => **txt = format!("All ({total_materials})"),
            Some(cat) => {
                let count = registry
                    .all_materials()
                    .filter(|d| d.category == cat)
                    .count();
                **txt = format!("{} ({count})", cat.label());
            }
        }
    }

    // Filter rows by selected category.
    for (marker, mut node) in &mut row_q {
        let visible = catalog_state
            .selected_category
            .is_none_or(|cat| cat == marker.category);
        let target = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
    }

    // Update each row's hotbar slot status.
    for (status_marker, mut txt, mut color) in &mut row_status_q {
        if let Some(slot) = hotbar.find_slot(status_marker.0) {
            **txt = format!("Slot [{}]", slot + 1);
            color.0 = Color::srgb(0.46, 0.94, 0.66);
        } else {
            **txt = "Click to Equip".to_string();
            color.0 = Color::srgb(0.68, 0.80, 0.96);
        }
    }

    // Hover/press/active styling, and live hover-to-preview in the 3D schematic panel.
    for (action, hovered, pressed, mut bg) in &mut btn_q {
        match *action {
            CatalogAction::SelectCategory(cat) => {
                let is_active = catalog_state.selected_category == cat;
                *bg = BackgroundColor(if pressed {
                    ROW_PRESS
                } else if is_active {
                    TAB_ACTIVE
                } else if hovered.get() {
                    TAB_HOVER
                } else {
                    TAB_NORMAL
                });
            }
            CatalogAction::EquipBlock(block_id) => {
                if hovered.get() {
                    catalog_state.preview_block = block_id;
                }
                let is_equipped = hotbar.find_slot(block_id).is_some();
                let is_previewed = catalog_state.preview_block == block_id;
                *bg = BackgroundColor(if pressed {
                    ROW_PRESS
                } else if hovered.get() {
                    ROW_HOVER
                } else if is_previewed {
                    ROW_PREVIEWED
                } else if is_equipped {
                    ROW_EQUIPPED
                } else {
                    ROW_NORMAL
                });
            }
            CatalogAction::EquipPreviewed => {
                *bg = BackgroundColor(if pressed {
                    ROW_PRESS
                } else if hovered.get() {
                    BTN_ACCENT_HOVER
                } else {
                    BTN_ACCENT
                });
            }
        }
    }
}
