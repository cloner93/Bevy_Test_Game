//! Native in-game live settings panel for tuning world generation, physics, and lighting.
//!
//! Press `Tab` to toggle the floating right-hand panel. Opening the panel unlocks
//! the mouse cursor so buttons can be clicked without recapturing the view.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::{Pressed, ScrollPosition};
use bevy::ui_widgets::{Activate, Button as UiButton};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::meshing::PendingMeshTasks;
use crate::player::{CursorLockState, Player, PlayerSettings};
use crate::world::VoxelWorld;
use crate::worldgen::{ActiveGenerator, DefaultTerrainGenerator, PendingGenTasks, WorldGenConfig};

const PANEL_BG: Color = Color::srgba(0.05, 0.07, 0.11, 0.88);
const BTN_NORMAL: Color = Color::srgba(0.18, 0.22, 0.30, 0.95);
const BTN_HOVER: Color = Color::srgba(0.28, 0.35, 0.48, 0.98);
const BTN_PRESS: Color = Color::srgba(0.38, 0.48, 0.65, 1.0);
const BTN_ACCENT: Color = Color::srgba(0.18, 0.46, 0.30, 0.96);
const BTN_ACCENT_HOVER: Color = Color::srgba(0.24, 0.58, 0.38, 1.0);
const SECTION_COLOR: Color = Color::srgb(0.62, 0.80, 1.0);

/// Marker component attached to the main directional sun light.
#[derive(Component, Debug)]
pub struct SunLight;

/// Marker component attached to the root node of the settings panel.
#[derive(Component, Debug)]
struct SettingsPanelRoot;

/// Collapsible container holding Developer Mode toggles & quick actions.
#[derive(Component, Debug)]
struct DevOptionsContainer;

/// Tracks whether the live settings panel is currently open.
#[derive(Resource, Default, Debug)]
pub struct SettingsPanelState {
    pub open: bool,
}

/// Live-editable lighting and sky atmosphere parameters.
#[derive(Resource, Clone, Debug)]
pub struct LightingSettings {
    pub sun_illuminance: f32,
    /// Elevation angle in degrees (`-15.0` night .. `85.0` high noon).
    pub sun_elevation_deg: f32,
    pub ambient_brightness: f32,
    pub shadows_enabled: bool,
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            sun_illuminance: 12_000.0,
            sun_elevation_deg: 52.0,
            ambient_brightness: 420.0,
            shadows_enabled: true,
        }
    }
}

impl LightingSettings {
    /// Computes the directional light transform for the current sun elevation.
    pub fn sun_transform(&self) -> Transform {
        let elev = self.sun_elevation_deg.to_radians();
        let azimuth = 0.65_f32;
        let dist = 100.0;
        let y = elev.sin() * dist;
        let horiz = elev.cos() * dist;
        let x = azimuth.cos() * horiz;
        let z = azimuth.sin() * horiz;
        Transform::from_xyz(x, y, z).looking_at(Vec3::ZERO, Vec3::Y)
    }
}

/// Computes a smooth sky background color blending night, sunset, and clear day.
pub fn sky_color_for_elevation(elevation_deg: f32) -> Color {
    let night = Vec3::new(0.04, 0.06, 0.14);
    let sunset = Vec3::new(0.88, 0.48, 0.30);
    let day = Vec3::new(0.56, 0.78, 0.96);

    let rgb = if elevation_deg <= -5.0 {
        night
    } else if elevation_deg < 4.0 {
        let t = (elevation_deg + 5.0) / 9.0;
        night.lerp(sunset, t)
    } else if elevation_deg < 16.0 {
        let t = (elevation_deg - 4.0) / 12.0;
        sunset.lerp(day, t)
    } else {
        day
    };

    Color::srgb(rgb.x, rgb.y, rgb.z)
}

#[derive(Component, Copy, Clone, Debug)]
enum SettingAction {
    SeedDec,
    SeedInc,
    SeedRandom,
    RenderDistDec,
    RenderDistInc,
    SeaLevelDec,
    SeaLevelInc,
    HeightScaleDec,
    HeightScaleInc,
    NoiseFreqDec,
    NoiseFreqInc,
    RegenerateWorld,
    WalkSpeedDec,
    WalkSpeedInc,
    JumpSpeedDec,
    JumpSpeedInc,
    GravityDec,
    GravityInc,
    FlySpeedDec,
    FlySpeedInc,
    SensDec,
    SensInc,
    SunAngleDec,
    SunAngleInc,
    SunLightDec,
    SunLightInc,
    AmbientDec,
    AmbientInc,
    ToggleShadows,
    ToggleDayNight,
    CycleWeather,
    ToggleDevMode,
    ToggleDevFullMap,
    ToggleDevTrail,
    ToggleDevChunkBorders,
    ToggleDevEntityDebug,
    DevTeleportWaypoint,
    DevTeleportSettlement,
    DevDiscoverAllBiomes,
    DevClearTrail,
    ResetDefaults,
}

impl SettingAction {
    fn is_accent(self) -> bool {
        matches!(self, SettingAction::RegenerateWorld)
    }
}

#[derive(Component, Copy, Clone, Debug)]
enum ValueLabel {
    Seed,
    RenderDistance,
    SeaLevel,
    HeightScale,
    NoiseFreq,
    WalkSpeed,
    JumpSpeed,
    Gravity,
    FlySpeed,
    MouseSens,
    SunAngle,
    SunLight,
    Ambient,
    Shadows,
    DayNight,
    Weather,
    DevMode,
    DevFullMap,
    DevTrail,
    DevChunkBorders,
    DevEntityDebug,
}

fn setup_settings_panel(mut commands: Commands) {
    commands
        .spawn((
            SettingsPanelRoot,
            ScrollPosition::default(),
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(12.0),
                right: Val::Px(12.0),
                width: Val::Px(310.0),
                max_height: Val::Px(696.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                display: Display::None,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BorderColor::all(Color::srgba(0.45, 0.56, 0.72, 0.5)),
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|panel| {
            // Header
            panel.spawn((
                Text::new("Live Settings (Tab to close)"),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                Node {
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                },
            ));

            // --- World Generation ---
            spawn_section_header(panel, "WORLD GENERATION");
            spawn_stepper_row(
                panel,
                "Seed",
                ValueLabel::Seed,
                SettingAction::SeedDec,
                SettingAction::SeedInc,
                Some(("Rnd", SettingAction::SeedRandom)),
            );
            spawn_stepper_row(
                panel,
                "Render Dist",
                ValueLabel::RenderDistance,
                SettingAction::RenderDistDec,
                SettingAction::RenderDistInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Sea Level",
                ValueLabel::SeaLevel,
                SettingAction::SeaLevelDec,
                SettingAction::SeaLevelInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Height Scale",
                ValueLabel::HeightScale,
                SettingAction::HeightScaleDec,
                SettingAction::HeightScaleInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Noise Freq",
                ValueLabel::NoiseFreq,
                SettingAction::NoiseFreqDec,
                SettingAction::NoiseFreqInc,
                None,
            );
            spawn_full_button(panel, "Regenerate World", SettingAction::RegenerateWorld);

            // --- Player Physics ---
            spawn_section_header(panel, "PLAYER PHYSICS");
            spawn_stepper_row(
                panel,
                "Walk Speed",
                ValueLabel::WalkSpeed,
                SettingAction::WalkSpeedDec,
                SettingAction::WalkSpeedInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Jump Speed",
                ValueLabel::JumpSpeed,
                SettingAction::JumpSpeedDec,
                SettingAction::JumpSpeedInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Gravity",
                ValueLabel::Gravity,
                SettingAction::GravityDec,
                SettingAction::GravityInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Fly Speed",
                ValueLabel::FlySpeed,
                SettingAction::FlySpeedDec,
                SettingAction::FlySpeedInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Mouse Sens",
                ValueLabel::MouseSens,
                SettingAction::SensDec,
                SettingAction::SensInc,
                None,
            );

            // --- Lighting & Atmosphere ---
            spawn_section_header(panel, "LIGHTING & SKY");
            spawn_stepper_row(
                panel,
                "Sun Angle",
                ValueLabel::SunAngle,
                SettingAction::SunAngleDec,
                SettingAction::SunAngleInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Sun Light",
                ValueLabel::SunLight,
                SettingAction::SunLightDec,
                SettingAction::SunLightInc,
                None,
            );
            spawn_stepper_row(
                panel,
                "Ambient",
                ValueLabel::Ambient,
                SettingAction::AmbientDec,
                SettingAction::AmbientInc,
                None,
            );
            spawn_toggle_row(
                panel,
                "Shadows",
                ValueLabel::Shadows,
                SettingAction::ToggleShadows,
            );
            spawn_toggle_row(
                panel,
                "Day/Night",
                ValueLabel::DayNight,
                SettingAction::ToggleDayNight,
            );
            spawn_toggle_row(
                panel,
                "Weather",
                ValueLabel::Weather,
                SettingAction::CycleWeather,
            );

            // Footer reset
            spawn_full_button(panel, "Reset Physics & Lighting", SettingAction::ResetDefaults);

            // --- Developer Mode ---
            spawn_section_header(panel, "DEVELOPER MODE (F3)");
            spawn_toggle_row(
                panel,
                "Developer Mode",
                ValueLabel::DevMode,
                SettingAction::ToggleDevMode,
            );
            panel
                .spawn((
                    DevOptionsContainer,
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        display: Display::None,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.28, 0.78, 0.56, 0.45)),
                    BackgroundColor(Color::srgba(0.04, 0.09, 0.08, 0.75)),
                ))
                .with_children(|dev| {
                    spawn_toggle_row(
                        dev,
                        "Full Map Reveal",
                        ValueLabel::DevFullMap,
                        SettingAction::ToggleDevFullMap,
                    );
                    spawn_toggle_row(
                        dev,
                        "Movement Trail",
                        ValueLabel::DevTrail,
                        SettingAction::ToggleDevTrail,
                    );
                    spawn_toggle_row(
                        dev,
                        "Chunk Borders",
                        ValueLabel::DevChunkBorders,
                        SettingAction::ToggleDevChunkBorders,
                    );
                    spawn_toggle_row(
                        dev,
                        "Entity/POI Debug",
                        ValueLabel::DevEntityDebug,
                        SettingAction::ToggleDevEntityDebug,
                    );
                    spawn_full_button(dev, "Teleport to Waypoint", SettingAction::DevTeleportWaypoint);
                    spawn_full_button(
                        dev,
                        "Teleport to Village/Town",
                        SettingAction::DevTeleportSettlement,
                    );
                    spawn_full_button(dev, "Discover All Biomes", SettingAction::DevDiscoverAllBiomes);
                    spawn_full_button(dev, "Clear Movement Trail", SettingAction::DevClearTrail);
                });

            // Keyboard shortcut helper for the Settings Panel screen.
            spawn_section_header(panel, "KEYBOARD SHORTCUTS");
            panel
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.40, 0.52, 0.70, 0.35)),
                    BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.72)),
                ))
                .with_children(|footer| {
                    crate::ui::spawn_key_helper_grid(
                        footer,
                        &[
                            ("Tab", "Close Settings"),
                            ("B", "Materials"),
                            ("M", "World Map"),
                            ("X", "Scan Site"),
                            ("V", "1st/3rd View"),
                            ("G", "Weather"),
                            ("F", "Fly Mode"),
                            ("H", "Toggle Keys"),
                        ],
                    );
                });
        });
}

fn spawn_section_header(parent: &mut ChildSpawnerCommands, title: &str) {
    parent.spawn((
        Text::new(title),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        TextColor(SECTION_COLOR),
        Node {
            margin: UiRect::new(Val::Px(0.0), Val::Px(0.0), Val::Px(6.0), Val::Px(1.0)),
            ..default()
        },
    ));
}

fn spawn_stepper_row(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    value_label: ValueLabel,
    dec_action: SettingAction,
    inc_action: SettingAction,
    extra: Option<(&str, SettingAction)>,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Px(24.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.88, 0.90, 0.94)),
                Node {
                    width: Val::Px(96.0),
                    ..default()
                },
            ));

            row.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|controls| {
                spawn_small_button(controls, "-", dec_action, 24.0);
                controls.spawn((
                    value_label,
                    Text::new("-"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    Node {
                        min_width: Val::Px(56.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                ));
                spawn_small_button(controls, "+", inc_action, 24.0);
                if let Some((extra_text, extra_action)) = extra {
                    spawn_small_button(controls, extra_text, extra_action, 36.0);
                }
            });
        });
}

fn spawn_toggle_row(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    value_label: ValueLabel,
    action: SettingAction,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Px(24.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.88, 0.90, 0.94)),
            ));
            row.spawn((
                UiButton,
                Hovered::default(),
                action,
                Node {
                    width: Val::Px(64.0),
                    height: Val::Px(22.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(BTN_NORMAL),
            ))
            .with_children(|btn| {
                btn.spawn((
                    value_label,
                    Text::new("ON"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });
        });
}

fn spawn_small_button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: SettingAction,
    width: f32,
) {
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            Node {
                width: Val::Px(width),
                height: Val::Px(22.0),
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
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn spawn_full_button(parent: &mut ChildSpawnerCommands, label: &str, action: SettingAction) {
    let base_bg = if action.is_accent() {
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
                height: Val::Px(26.0),
                margin: UiRect::top(Val::Px(4.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(base_bg),
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn toggle_settings_panel(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<SettingsPanelState>,
    mut map_state: Option<ResMut<crate::exploration::WorldMapState>>,
    mut catalog_state: Option<ResMut<crate::ui::MaterialCatalogState>>,
    mut lock_state: ResMut<CursorLockState>,
    mut panel_q: Query<&mut Node, With<SettingsPanelRoot>>,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::Tab) {
        state.open = !state.open;
        if state.open {
            if let Some(map) = map_state.as_mut() {
                map.open = false;
            }
            if let Some(catalog) = catalog_state.as_mut() {
                catalog.open = false;
            }
            lock_state.locked = false;
            lock_state.just_locked = false;
            if let Ok(mut cursor) = cursor_q.single_mut() {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            }
        }
    }

    if let Ok(mut node) = panel_q.single_mut() {
        let target = if state.open {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != target {
            node.display = target;
        }
    }
}

fn update_button_visuals(
    state: Res<SettingsPanelState>,
    mut btn_q: Query<(&SettingAction, &Hovered, Has<Pressed>, &mut BackgroundColor)>,
) {
    if !state.open {
        return;
    }

    for (&action, hovered, pressed, mut bg) in &mut btn_q {
        let base = if action.is_accent() {
            BTN_ACCENT
        } else {
            BTN_NORMAL
        };
        let hover = if action.is_accent() {
            BTN_ACCENT_HOVER
        } else {
            BTN_HOVER
        };

        *bg = BackgroundColor(if pressed {
            BTN_PRESS
        } else if hovered.get() {
            hover
        } else {
            base
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn on_setting_button_activate(
    activate: On<Activate>,
    mut commands: Commands,
    state: Res<SettingsPanelState>,
    mut gen_config: ResMut<WorldGenConfig>,
    mut active_gen: ResMut<ActiveGenerator>,
    mut player_settings: ResMut<PlayerSettings>,
    mut lighting: ResMut<LightingSettings>,
    mut world: ResMut<VoxelWorld>,
    mut pending_gen: ResMut<PendingGenTasks>,
    mut pending_mesh: ResMut<PendingMeshTasks>,
    mut exploration: Option<ResMut<crate::exploration::ExplorationState>>,
    mut atmosphere: Option<ResMut<crate::atmosphere::AtmosphereState>>,
    mut dev_tools: Option<ResMut<crate::dev_tools::DevToolsState>>,
    mut player_q: Query<(&mut Player, &mut Transform)>,
    action_q: Query<&SettingAction>,
) {
    if !state.open {
        return;
    }
    let Ok(&action) = action_q.get(activate.entity) else {
        return;
    };

    let mut regenerate = false;
    match action {
        SettingAction::SeedDec => gen_config.seed = gen_config.seed.wrapping_sub(1),
        SettingAction::SeedInc => gen_config.seed = gen_config.seed.wrapping_add(1),
        SettingAction::SeedRandom => {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos() ^ (d.as_secs() as u32))
                .unwrap_or(12_345);
            gen_config.seed = nanos % 100_000;
        }
        SettingAction::RenderDistDec => {
            gen_config.render_distance = (gen_config.render_distance - 1).max(2);
        }
        SettingAction::RenderDistInc => {
            gen_config.render_distance = (gen_config.render_distance + 1).min(12);
        }
        SettingAction::SeaLevelDec => {
            gen_config.sea_level = (gen_config.sea_level - 1).max(0);
        }
        SettingAction::SeaLevelInc => {
            gen_config.sea_level = (gen_config.sea_level + 1).min(28);
        }
        SettingAction::HeightScaleDec => {
            gen_config.terrain_height_scale = (gen_config.terrain_height_scale - 2.0).max(6.0);
        }
        SettingAction::HeightScaleInc => {
            gen_config.terrain_height_scale = (gen_config.terrain_height_scale + 2.0).min(46.0);
        }
        SettingAction::NoiseFreqDec => {
            gen_config.noise_frequency = (gen_config.noise_frequency - 0.002).max(0.005);
        }
        SettingAction::NoiseFreqInc => {
            gen_config.noise_frequency = (gen_config.noise_frequency + 0.002).min(0.029);
        }
        SettingAction::RegenerateWorld => regenerate = true,
        SettingAction::WalkSpeedDec => {
            player_settings.walk_speed = (player_settings.walk_speed - 1.0).max(2.0);
        }
        SettingAction::WalkSpeedInc => {
            player_settings.walk_speed = (player_settings.walk_speed + 1.0).min(20.0);
        }
        SettingAction::JumpSpeedDec => {
            player_settings.jump_speed = (player_settings.jump_speed - 0.5).max(3.0);
        }
        SettingAction::JumpSpeedInc => {
            player_settings.jump_speed = (player_settings.jump_speed + 0.5).min(18.0);
        }
        SettingAction::GravityDec => {
            player_settings.gravity = (player_settings.gravity - 2.0).max(4.0);
        }
        SettingAction::GravityInc => {
            player_settings.gravity = (player_settings.gravity + 2.0).min(50.0);
        }
        SettingAction::FlySpeedDec => {
            player_settings.fly_speed = (player_settings.fly_speed - 2.0).max(4.0);
        }
        SettingAction::FlySpeedInc => {
            player_settings.fly_speed = (player_settings.fly_speed + 2.0).min(40.0);
        }
        SettingAction::SensDec => {
            player_settings.mouse_sensitivity =
                (player_settings.mouse_sensitivity - 0.0004).max(0.0006);
        }
        SettingAction::SensInc => {
            player_settings.mouse_sensitivity =
                (player_settings.mouse_sensitivity + 0.0004).min(0.0080);
        }
        SettingAction::SunAngleDec => {
            lighting.sun_elevation_deg = (lighting.sun_elevation_deg - 5.0).max(-15.0);
        }
        SettingAction::SunAngleInc => {
            lighting.sun_elevation_deg = (lighting.sun_elevation_deg + 5.0).min(85.0);
        }
        SettingAction::SunLightDec => {
            lighting.sun_illuminance = (lighting.sun_illuminance - 1_500.0).max(0.0);
        }
        SettingAction::SunLightInc => {
            lighting.sun_illuminance = (lighting.sun_illuminance + 1_500.0).min(30_000.0);
        }
        SettingAction::AmbientDec => {
            lighting.ambient_brightness = (lighting.ambient_brightness - 60.0).max(0.0);
        }
        SettingAction::AmbientInc => {
            lighting.ambient_brightness = (lighting.ambient_brightness + 60.0).min(1_200.0);
        }
        SettingAction::ToggleShadows => {
            lighting.shadows_enabled = !lighting.shadows_enabled;
        }
        SettingAction::ToggleDayNight => {
            if let Some(atm) = atmosphere.as_mut() {
                atm.auto_day_night = !atm.auto_day_night;
            }
        }
        SettingAction::CycleWeather => {
            if let Some(atm) = atmosphere.as_mut() {
                atm.weather = atm.weather.next();
            }
        }
        SettingAction::ToggleDevMode => {
            if let Some(dev) = dev_tools.as_mut() {
                dev.enabled = !dev.enabled;
                if let Some(exp) = exploration.as_mut() {
                    exp.map_dirty = true;
                }
            }
        }
        SettingAction::ToggleDevFullMap => {
            if let Some(dev) = dev_tools.as_mut() {
                dev.reveal_full_map = !dev.reveal_full_map;
                if let Some(exp) = exploration.as_mut() {
                    exp.map_dirty = true;
                }
            }
        }
        SettingAction::ToggleDevTrail => {
            if let Some(dev) = dev_tools.as_mut() {
                dev.show_movement_trail = !dev.show_movement_trail;
                if let Some(exp) = exploration.as_mut() {
                    exp.map_dirty = true;
                }
            }
        }
        SettingAction::ToggleDevChunkBorders => {
            if let Some(dev) = dev_tools.as_mut() {
                dev.show_chunk_borders = !dev.show_chunk_borders;
            }
        }
        SettingAction::ToggleDevEntityDebug => {
            if let Some(dev) = dev_tools.as_mut() {
                dev.show_entity_debug = !dev.show_entity_debug;
            }
        }
        SettingAction::DevTeleportWaypoint => {
            if let Some(exp) = exploration.as_deref()
                && let Some(wp) = &exp.custom_waypoint
                && let Ok((mut player, mut tf)) = player_q.single_mut()
            {
                crate::dev_tools::teleport_player_safely(
                    wp.world_xz,
                    active_gen.0.as_ref(),
                    gen_config.sea_level,
                    player_settings.half_extents.y,
                    &mut player,
                    &mut tf,
                );
            }
        }
        SettingAction::DevTeleportSettlement => {
            if let Ok((mut player, mut tf)) = player_q.single_mut() {
                let p_xz = Vec2::new(tf.translation.x, tf.translation.z);
                let px = p_xz.x.floor() as i32;
                let pz = p_xz.y.floor() as i32;
                let nearest = active_gen
                    .0
                    .landmarks_in_bounds(IVec2::new(px - 800, pz - 800), IVec2::new(px + 800, pz + 800))
                    .into_iter()
                    .filter(|lm| {
                        matches!(
                            lm.kind,
                            crate::worldgen::LandmarkKind::Village
                                | crate::worldgen::LandmarkKind::Town
                        )
                    })
                    .min_by(|a, b| {
                        let da = Vec2::new(a.position.x as f32, a.position.z as f32)
                            .distance_squared(p_xz);
                        let db = Vec2::new(b.position.x as f32, b.position.z as f32)
                            .distance_squared(p_xz);
                        da.total_cmp(&db)
                    });
                if let Some(lm) = nearest {
                    crate::dev_tools::teleport_player_safely(
                        Vec2::new(lm.position.x as f32 + 0.5, lm.position.z as f32 + 12.0),
                        active_gen.0.as_ref(),
                        gen_config.sea_level,
                        player_settings.half_extents.y,
                        &mut player,
                        &mut tf,
                    );
                }
            }
        }
        SettingAction::DevDiscoverAllBiomes => {
            if let Some(exp) = exploration.as_mut() {
                for b in crate::worldgen::Biome::ALL {
                    exp.discovered_biomes.insert(b);
                }
            }
        }
        SettingAction::DevClearTrail => {
            if let Some(dev) = dev_tools.as_mut() {
                dev.clear_trail();
                if let Some(exp) = exploration.as_mut() {
                    exp.map_dirty = true;
                }
            }
        }
        SettingAction::ResetDefaults => {
            *player_settings = PlayerSettings::default();
            *lighting = LightingSettings::default();
        }
    }

    if regenerate {
        let new_gen = DefaultTerrainGenerator::from_config(&gen_config);
        for entity in world.clear_all_chunks() {
            commands.entity(entity).despawn();
        }
        pending_gen.clear();
        pending_mesh.clear();

        if let Ok((mut player, mut tf)) = player_q.single_mut() {
            let px = tf.translation.x.floor() as i32;
            let pz = tf.translation.z.floor() as i32;
            let surface_y = new_gen.surface_height(px, pz).max(gen_config.sea_level);
            let safe_y = surface_y as f32 + 1.0 + player_settings.half_extents.y + 1.5;
            if tf.translation.y < safe_y || !player.fly_mode {
                tf.translation.y = safe_y;
            }
            player.velocity = Vec3::ZERO;
            player.grounded = false;
        }

        if let Some(exp) = exploration.as_mut() {
            exp.reset();
        }

        active_gen.0 = Arc::new(new_gen);
    }
}

fn apply_lighting_settings(
    lighting: Res<LightingSettings>,
    gen_config: Res<WorldGenConfig>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform), With<SunLight>>,
    mut fog_q: Query<&mut DistanceFog, With<crate::player::PlayerCamera>>,
) {
    if !lighting.is_changed() && !gen_config.is_changed() {
        return;
    }

    if let Ok((mut light, mut tf)) = sun_q.single_mut() {
        light.illuminance = lighting.sun_illuminance;
        light.shadow_maps_enabled = lighting.shadows_enabled;
        *tf = lighting.sun_transform();
    }

    let sky = sky_color_for_elevation(lighting.sun_elevation_deg);
    ambient.brightness = lighting.ambient_brightness;
    clear_color.0 = sky;

    let view_dist = gen_config.render_distance as f32 * 16.0;
    for mut fog in &mut fog_q {
        fog.color = sky;
        fog.falloff = FogFalloff::Linear {
            start: view_dist * 0.58,
            end: view_dist * 0.96,
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_setting_labels(
    state: Res<SettingsPanelState>,
    gen_config: Res<WorldGenConfig>,
    player_settings: Res<PlayerSettings>,
    lighting: Res<LightingSettings>,
    atmosphere: Option<Res<crate::atmosphere::AtmosphereState>>,
    dev_tools: Option<Res<crate::dev_tools::DevToolsState>>,
    mut dev_container_q: Query<&mut Node, With<DevOptionsContainer>>,
    mut labels_q: Query<(&ValueLabel, &mut Text)>,
) {
    if !state.open {
        return;
    }

    let dev_ref = dev_tools.as_deref();
    let dev_on = dev_ref.is_some_and(|d| d.enabled);
    if let Ok(mut node) = dev_container_q.single_mut() {
        let target = if dev_on { Display::Flex } else { Display::None };
        if node.display != target {
            node.display = target;
        }
    }

    let on_off = |v: bool| if v { "ON" } else { "OFF" }.to_string();

    for (label, mut text) in &mut labels_q {
        **text = match label {
            ValueLabel::Seed => format!("{}", gen_config.seed),
            ValueLabel::RenderDistance => format!("{}", gen_config.render_distance),
            ValueLabel::SeaLevel => format!("{}", gen_config.sea_level),
            ValueLabel::HeightScale => format!("{:.0}", gen_config.terrain_height_scale),
            ValueLabel::NoiseFreq => format!("{:.3}", gen_config.noise_frequency),
            ValueLabel::WalkSpeed => format!("{:.1}", player_settings.walk_speed),
            ValueLabel::JumpSpeed => format!("{:.1}", player_settings.jump_speed),
            ValueLabel::Gravity => format!("{:.0}", player_settings.gravity),
            ValueLabel::FlySpeed => format!("{:.0}", player_settings.fly_speed),
            ValueLabel::MouseSens => format!("{:.4}", player_settings.mouse_sensitivity),
            ValueLabel::SunAngle => format!("{:.0}°", lighting.sun_elevation_deg),
            ValueLabel::SunLight => format!("{:.0}", lighting.sun_illuminance),
            ValueLabel::Ambient => format!("{:.0}", lighting.ambient_brightness),
            ValueLabel::Shadows => {
                if lighting.shadows_enabled {
                    "ON".to_string()
                } else {
                    "OFF".to_string()
                }
            }
            ValueLabel::DayNight => {
                if atmosphere.as_deref().is_some_and(|a| a.auto_day_night) {
                    "AUTO".to_string()
                } else {
                    "MANUAL".to_string()
                }
            }
            ValueLabel::Weather => atmosphere
                .as_deref()
                .map(|a| a.weather.label().to_string())
                .unwrap_or_else(|| "Clear".to_string()),
            ValueLabel::DevMode => on_off(dev_on),
            ValueLabel::DevFullMap => on_off(dev_ref.is_some_and(|d| d.reveal_full_map)),
            ValueLabel::DevTrail => on_off(dev_ref.is_some_and(|d| d.show_movement_trail)),
            ValueLabel::DevChunkBorders => on_off(dev_ref.is_some_and(|d| d.show_chunk_borders)),
            ValueLabel::DevEntityDebug => on_off(dev_ref.is_some_and(|d| d.show_entity_debug)),
        };
    }
}

fn scroll_settings_panel(
    state: Res<SettingsPanelState>,
    scroll: Res<AccumulatedMouseScroll>,
    mut panel_q: Query<(&mut ScrollPosition, &ComputedNode), With<SettingsPanelRoot>>,
) {
    if !state.open || scroll.delta.y.abs() < 0.001 {
        return;
    }
    let Ok((mut scroll_pos, computed)) = panel_q.single_mut() else {
        return;
    };
    let inv_scale = computed.inverse_scale_factor();
    let max_scroll = ((computed.content_size().y - computed.size().y) * inv_scale).max(0.0);
    let dy = match scroll.unit {
        MouseScrollUnit::Line => -scroll.delta.y * 34.0,
        MouseScrollUnit::Pixel => -scroll.delta.y,
    };
    scroll_pos.y = (scroll_pos.y + dy).clamp(0.0, max_scroll);
}

/// Plugin providing the toggleable live in-game settings panel.
pub struct SettingsPanelPlugin;

impl Plugin for SettingsPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SettingsPanelState>()
            .init_resource::<LightingSettings>()
            .add_systems(Startup, setup_settings_panel)
            .add_observer(on_setting_button_activate)
            .add_systems(
                Update,
                (
                    toggle_settings_panel,
                    scroll_settings_panel,
                    update_button_visuals,
                    apply_lighting_settings,
                    sync_setting_labels,
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_color_is_darker_at_night_than_day() {
        let night = sky_color_for_elevation(-10.0).to_linear();
        let day = sky_color_for_elevation(50.0).to_linear();
        let night_lum = night.red + night.green + night.blue;
        let day_lum = day.red + day.green + day.blue;
        assert!(day_lum > night_lum * 5.0);
    }

    #[test]
    fn default_lighting_settings_match_expected_baseline() {
        let defaults = LightingSettings::default();
        assert!(defaults.sun_illuminance > 0.0);
        assert!(defaults.sun_elevation_deg > 0.0);
        assert!(defaults.shadows_enabled);
    }
}
