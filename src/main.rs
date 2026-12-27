//! Entrypoint wiring together all voxel game plugins and scene lighting.

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use bevy_voxel_game::blocks::BlocksPlugin;
use bevy_voxel_game::interaction::InteractionPlugin;
use bevy_voxel_game::meshing::MeshingPlugin;
use bevy_voxel_game::player::PlayerPlugin;
use bevy_voxel_game::ui::UiPlugin;
use bevy_voxel_game::world::WorldPlugin;
use bevy_voxel_game::worldgen::WorldGenPlugin;

fn setup_environment(
    mut commands: Commands,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if let Ok(mut cursor) = cursor_q.single_mut() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }

    // Angled directional sunlight for clear voxel face contrast.
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(60.0, 90.0, 45.0).looking_at(Vec3::ZERO, Vec3::Y),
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
        .insert_resource(ClearColor(Color::srgb(0.56, 0.78, 0.96)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.90, 0.94, 1.0),
            brightness: 420.0,
            ..default()
        })
        .add_plugins((
            BlocksPlugin,
            WorldPlugin,
            WorldGenPlugin,
            MeshingPlugin,
            PlayerPlugin,
            InteractionPlugin,
            UiPlugin,
        ))
        .add_systems(Startup, setup_environment)
        .run();
}
