//! Entrypoint wiring together all voxel game plugins and scene lighting.

use bevy::camera::visibility::RenderLayers;
use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use bevy_voxel_game::atmosphere::{AtmospherePlugin, LightingSettings, SunLight};
use bevy_voxel_game::blocks::BlocksPlugin;
use bevy_voxel_game::core::CorePlugin;
use bevy_voxel_game::dev_tools::DevToolsPlugin;
use bevy_voxel_game::exploration::ExplorationPlugin;
use bevy_voxel_game::interaction::InteractionPlugin;
use bevy_voxel_game::meshing::MeshingPlugin;
use bevy_voxel_game::player::PlayerPlugin;
use bevy_voxel_game::settings_panel::SettingsPanelPlugin;
use bevy_voxel_game::ui::UiPlugin;
use bevy_voxel_game::wildlife::WildlifePlugin;
use bevy_voxel_game::world::WorldPlugin;
use bevy_voxel_game::worldgen::WorldGenPlugin;

fn setup_environment(
    mut commands: Commands,
    lighting: Res<LightingSettings>,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if let Ok(mut cursor) = cursor_q.single_mut() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }

    // Angled directional sunlight with crisp near-cascade shadows and tuned bias (no peter-panning).
    // Includes layer 1 so the player's head still casts a complete shadow in 1st-person view.
    let cascade_config = CascadeShadowConfigBuilder {
        num_cascades: 4,
        first_cascade_far_bound: 14.0,
        maximum_distance: 110.0,
        ..default()
    }
    .build();

    commands.spawn((
        SunLight,
        DirectionalLight {
            illuminance: lighting.sun_illuminance,
            shadow_maps_enabled: lighting.shadows_enabled,
            shadow_depth_bias: 0.015,
            shadow_normal_bias: 0.45,
            ..default()
        },
        cascade_config,
        RenderLayers::from_layers(&[0, 1]),
        lighting.sun_transform(),
    ));
}

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Bevy Voxel Game".to_string(),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(FrameTimeDiagnosticsPlugin::default())
        .insert_resource(DirectionalLightShadowMap { size: 2048 })
        .insert_resource(ClearColor(Color::srgb(0.56, 0.78, 0.96)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.90, 0.94, 1.0),
            brightness: 420.0,
            ..default()
        })
        .add_plugins((
            CorePlugin,
            BlocksPlugin,
            WorldPlugin,
            WorldGenPlugin,
            MeshingPlugin,
            PlayerPlugin,
            InteractionPlugin,
            ExplorationPlugin,
            AtmospherePlugin,
            WildlifePlugin,
            DevToolsPlugin,
            SettingsPanelPlugin,
            UiPlugin,
        ))
        .add_systems(Startup, setup_environment)
        .run();
}
