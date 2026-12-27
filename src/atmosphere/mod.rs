//! Living sky & weather: automated day/night cycle, sun, moon, twinkling stars,
//! aurora borealis, drifting 3D voxel clouds, rain/snow/sandstorm particles, lightning, and fireflies.

pub mod lighting;

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::core::{ActiveModal, GameSet, hash_u32};
use crate::exploration::ExplorationState;
use crate::player::Player;
use crate::worldgen::Biome;
pub use lighting::{LightingSettings, SunLight, sky_color_for_elevation};

/// Active weather condition (can cycle automatically or manually via `G` / Settings Panel).
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum WeatherKind {
    #[default]
    Clear,
    Rain,
    Snow,
    Storm,
}

impl WeatherKind {
    pub const fn label(self) -> &'static str {
        match self {
            WeatherKind::Clear => "Clear",
            WeatherKind::Rain => "Rain",
            WeatherKind::Snow => "Snow",
            WeatherKind::Storm => "Storm",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            WeatherKind::Clear => WeatherKind::Rain,
            WeatherKind::Rain => WeatherKind::Snow,
            WeatherKind::Snow => WeatherKind::Storm,
            WeatherKind::Storm => WeatherKind::Clear,
        }
    }
}

/// Global atmospheric state driving celestial bodies, clouds, and precipitation.
#[derive(Resource, Debug)]
pub struct AtmosphereState {
    /// When `true`, sun elevation advances smoothly through dawn, noon, sunset, and night.
    pub auto_day_night: bool,
    /// Full day/night cycle duration in real seconds (default: 4 minutes).
    pub day_length_secs: f32,
    /// Normalized time of day in `[0.0, 1.0)` (`0.25` = high noon, `0.75` = midnight).
    pub time_of_day: f32,
    /// Current weather condition.
    pub weather: WeatherKind,
    /// Brief lightning flash intensity in `[0.0, 1.0]` during storms.
    pub lightning_flash: f32,
    lightning_cooldown: f32,
}

impl Default for AtmosphereState {
    fn default() -> Self {
        Self {
            auto_day_night: true,
            day_length_secs: 240.0,
            time_of_day: 0.20, // crisp morning light at startup
            weather: WeatherKind::Clear,
            lightning_flash: 0.0,
            lightning_cooldown: 6.0,
        }
    }
}

#[derive(Component)]
struct SkySunBody;

#[derive(Component)]
struct SkyMoonBody;

#[derive(Component)]
struct SkyStar {
    dir: Vec3,
}

#[derive(Component)]
struct SkyAuroraRibbon {
    offset: Vec3,
    phase: f32,
}

#[derive(Component)]
struct VoxelCloud {
    local_offset: Vec3,
    speed: f32,
}

#[derive(Component)]
struct WeatherDrop {
    offset: Vec3,
    fall_speed: f32,
    drift: Vec2,
}

#[derive(Component)]
struct NightFirefly {
    anchor_offset: Vec3,
    phase: f32,
}

#[derive(Resource)]
struct WeatherMaterials {
    rain: Handle<StandardMaterial>,
    snow: Handle<StandardMaterial>,
    sand: Handle<StandardMaterial>,
}

const CLOUD_SPAN: f32 = 170.0;
const WEATHER_RADIUS: f32 = 28.0;
const WEATHER_HEIGHT: f32 = 26.0;

fn setup_atmosphere(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // 1. Visible Sun & Moon cubes riding along the sky dome around the player.
    let sun_mesh = meshes.add(Cuboid::new(14.0, 14.0, 14.0));
    let sun_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.94, 0.68),
        unlit: true,
        ..default()
    });
    commands.spawn((
        SkySunBody,
        NotShadowCaster,
        Mesh3d(sun_mesh),
        MeshMaterial3d(sun_mat),
        Transform::default(),
    ));

    let moon_mesh = meshes.add(Cuboid::new(10.5, 10.5, 10.5));
    let moon_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.90, 1.0),
        unlit: true,
        ..default()
    });
    commands.spawn((
        SkyMoonBody,
        NotShadowCaster,
        Mesh3d(moon_mesh),
        MeshMaterial3d(moon_mat),
        Transform::default(),
    ));

    // 2. Starfield (80 voxel stars distributed across the upper hemisphere).
    let star_mesh = meshes.add(Cuboid::new(1.1, 1.1, 1.1));
    let star_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.97, 1.0),
        unlit: true,
        ..default()
    });
    for i in 0..80_u32 {
        let h1 = hash_u32(i * 31 + 7);
        let h2 = hash_u32(i * 47 + 13);
        let azimuth = (h1 as f32 / u32::MAX as f32) * std::f32::consts::TAU;
        let elev = 0.14 + (h2 as f32 / u32::MAX as f32) * 1.32;
        let dir = Vec3::new(
            elev.cos() * azimuth.cos(),
            elev.sin(),
            elev.cos() * azimuth.sin(),
        );
        commands.spawn((
            SkyStar { dir },
            NotShadowCaster,
            Mesh3d(star_mesh.clone()),
            MeshMaterial3d(star_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }

    // 3. Aurora Borealis ribbons (visible at night over SnowyPeaks).
    let aurora_mesh = meshes.add(Cuboid::new(42.0, 9.0, 1.6));
    let aurora_mat_a = materials.add(StandardMaterial {
        base_color: Color::srgba(0.18, 0.95, 0.72, 0.42),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let aurora_mat_b = materials.add(StandardMaterial {
        base_color: Color::srgba(0.32, 0.70, 1.0, 0.36),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    for i in 0..5_usize {
        let mat = if i % 2 == 0 {
            aurora_mat_a.clone()
        } else {
            aurora_mat_b.clone()
        };
        commands.spawn((
            SkyAuroraRibbon {
                offset: Vec3::new((i as f32 - 2.0) * 34.0, 74.0 + (i as f32 * 2.5), -95.0),
                phase: i as f32 * 1.3,
            },
            NotShadowCaster,
            Mesh3d(aurora_mesh.clone()),
            MeshMaterial3d(mat),
            Transform::default(),
            Visibility::Hidden,
        ));
    }

    // 4. Drifting 3D voxel cloud clusters high overhead.
    let cloud_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.96, 0.98, 1.0, 0.88),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    for i in 0..22_u32 {
        let hx = hash_u32(i * 19 + 3) as f32 / u32::MAX as f32;
        let hz = hash_u32(i * 29 + 11) as f32 / u32::MAX as f32;
        let hw = hash_u32(i * 43 + 5) as f32 / u32::MAX as f32;
        let w = 10.0 + hw * 16.0;
        let d = 7.0 + (1.0 - hw) * 11.0;
        let h = 2.6 + (i % 3) as f32 * 0.9;
        let mesh = meshes.add(Cuboid::new(w, h, d));
        let offset = Vec3::new(
            (hx - 0.5) * CLOUD_SPAN * 2.0,
            68.0 + (i % 4) as f32 * 3.0,
            (hz - 0.5) * CLOUD_SPAN * 2.0,
        );
        commands.spawn((
            VoxelCloud {
                local_offset: offset,
                speed: 1.6 + (i % 5) as f32 * 0.35,
            },
            NotShadowCaster,
            Mesh3d(mesh),
            MeshMaterial3d(cloud_mat.clone()),
            Transform::from_translation(offset),
        ));
    }

    // 5. Weather precipitation particle pool (rain streaks / snow flakes / desert dust).
    let drop_mesh = meshes.add(Cuboid::new(0.08, 0.55, 0.08));
    let rain_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.62, 0.78, 0.98, 0.72),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let snow_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.98, 1.0, 0.90),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let sand_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.90, 0.78, 0.52, 0.65),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.insert_resource(WeatherMaterials {
        rain: rain_mat.clone(),
        snow: snow_mat,
        sand: sand_mat,
    });

    for i in 0..140_u32 {
        let rx = (hash_u32(i * 17 + 1) as f32 / u32::MAX as f32 - 0.5) * 2.0 * WEATHER_RADIUS;
        let ry = (hash_u32(i * 23 + 2) as f32 / u32::MAX as f32) * WEATHER_HEIGHT;
        let rz = (hash_u32(i * 37 + 3) as f32 / u32::MAX as f32 - 0.5) * 2.0 * WEATHER_RADIUS;
        commands.spawn((
            WeatherDrop {
                offset: Vec3::new(rx, ry, rz),
                fall_speed: 15.0 + (i % 7) as f32 * 1.5,
                drift: Vec2::new(1.2, 0.6),
            },
            NotShadowCaster,
            Mesh3d(drop_mesh.clone()),
            MeshMaterial3d(rain_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }

    // 6. Nighttime fireflies in Forest / Swamp / Plains.
    let fly_mesh = meshes.add(Cuboid::new(0.16, 0.16, 0.16));
    let fly_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 1.0, 0.42),
        unlit: true,
        ..default()
    });
    for i in 0..24_u32 {
        let rx = (hash_u32(i * 53 + 9) as f32 / u32::MAX as f32 - 0.5) * 32.0;
        let ry = (hash_u32(i * 61 + 5) as f32 / u32::MAX as f32) * 5.0 - 1.0;
        let rz = (hash_u32(i * 71 + 7) as f32 / u32::MAX as f32 - 0.5) * 32.0;
        commands.spawn((
            NightFirefly {
                anchor_offset: Vec3::new(rx, ry, rz),
                phase: i as f32 * 0.9,
            },
            NotShadowCaster,
            Mesh3d(fly_mesh.clone()),
            MeshMaterial3d(fly_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

fn handle_weather_shortcut(
    keys: Res<ButtonInput<KeyCode>>,
    modal: Res<ActiveModal>,
    mut atm: ResMut<AtmosphereState>,
) {
    if modal.any_open() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        atm.weather = atm.weather.next();
    }
}

fn update_day_night_and_lighting(
    time: Res<Time>,
    mut atm: ResMut<AtmosphereState>,
    mut lighting: ResMut<LightingSettings>,
) {
    let dt = time.delta_secs().min(0.1);

    if atm.auto_day_night {
        atm.time_of_day = (atm.time_of_day + dt / atm.day_length_secs.max(20.0)) % 1.0;
        let angle = atm.time_of_day * std::f32::consts::TAU;
        // Sinusoidal elevation from -22° (midnight) to +78° (high noon).
        let elev_deg = angle.sin() * 50.0 + 28.0;
        lighting.sun_elevation_deg = elev_deg.clamp(-15.0, 85.0);

        let daylight = ((lighting.sun_elevation_deg + 8.0) / 38.0).clamp(0.0, 1.0);
        let weather_dim = match atm.weather {
            WeatherKind::Clear => 1.0,
            WeatherKind::Rain | WeatherKind::Snow => 0.68,
            WeatherKind::Storm => 0.45,
        };
        lighting.sun_illuminance = (12_000.0 * daylight * weather_dim) + atm.lightning_flash * 16_000.0;
        lighting.ambient_brightness =
            (110.0 + 310.0 * daylight) * weather_dim + atm.lightning_flash * 520.0;
    }

    // Storm lightning flash timer.
    if atm.weather == WeatherKind::Storm {
        atm.lightning_flash = (atm.lightning_flash - dt * 4.5).max(0.0);
        atm.lightning_cooldown -= dt;
        if atm.lightning_cooldown <= 0.0 {
            atm.lightning_flash = 1.0;
            atm.lightning_cooldown = 5.5 + (time.elapsed_secs().sin().abs() * 6.5);
        }
    } else {
        atm.lightning_flash = 0.0;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_sky_and_weather_visuals(
    time: Res<Time>,
    atm: Res<AtmosphereState>,
    lighting: Res<LightingSettings>,
    exploration: Option<Res<ExplorationState>>,
    weather_mats: Res<WeatherMaterials>,
    player_q: Query<&Transform, With<Player>>,
    mut sun_q: Query<
        &mut Transform,
        (
            With<SkySunBody>,
            Without<Player>,
            Without<SkyMoonBody>,
            Without<SkyStar>,
            Without<SkyAuroraRibbon>,
            Without<VoxelCloud>,
            Without<WeatherDrop>,
            Without<NightFirefly>,
        ),
    >,
    mut moon_q: Query<
        &mut Transform,
        (
            With<SkyMoonBody>,
            Without<Player>,
            Without<SkySunBody>,
            Without<SkyStar>,
            Without<SkyAuroraRibbon>,
            Without<VoxelCloud>,
            Without<WeatherDrop>,
            Without<NightFirefly>,
        ),
    >,
    mut star_q: Query<
        (&SkyStar, &mut Transform, &mut Visibility),
        (
            Without<Player>,
            Without<SkySunBody>,
            Without<SkyMoonBody>,
            Without<SkyAuroraRibbon>,
            Without<VoxelCloud>,
            Without<WeatherDrop>,
            Without<NightFirefly>,
        ),
    >,
    mut aurora_q: Query<
        (&SkyAuroraRibbon, &mut Transform, &mut Visibility),
        (
            Without<Player>,
            Without<SkySunBody>,
            Without<SkyMoonBody>,
            Without<SkyStar>,
            Without<VoxelCloud>,
            Without<WeatherDrop>,
            Without<NightFirefly>,
        ),
    >,
    mut cloud_q: Query<
        (&mut VoxelCloud, &mut Transform),
        (
            Without<Player>,
            Without<SkySunBody>,
            Without<SkyMoonBody>,
            Without<SkyStar>,
            Without<SkyAuroraRibbon>,
            Without<WeatherDrop>,
            Without<NightFirefly>,
        ),
    >,
    mut drop_q: Query<
        (
            &mut WeatherDrop,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (
            Without<Player>,
            Without<SkySunBody>,
            Without<SkyMoonBody>,
            Without<SkyStar>,
            Without<SkyAuroraRibbon>,
            Without<VoxelCloud>,
            Without<NightFirefly>,
        ),
    >,
    mut fly_q: Query<
        (&NightFirefly, &mut Transform, &mut Visibility),
        (
            Without<Player>,
            Without<SkySunBody>,
            Without<SkyMoonBody>,
            Without<SkyStar>,
            Without<SkyAuroraRibbon>,
            Without<VoxelCloud>,
            Without<WeatherDrop>,
        ),
    >,
) {
    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let p = player_tf.translation;
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let biome = exploration.map(|e| e.current_biome).unwrap_or(Biome::Plains);
    let is_night = lighting.sun_elevation_deg < 4.0;

    // Sun & Moon positions orbiting around the player at 190 blocks.
    let elev = lighting.sun_elevation_deg.to_radians();
    let azimuth = 0.65_f32;
    let sun_dir = Vec3::new(
        azimuth.cos() * elev.cos(),
        elev.sin(),
        azimuth.sin() * elev.cos(),
    );
    if let Ok(mut sun_tf) = sun_q.single_mut() {
        sun_tf.translation = p + sun_dir * 190.0;
        sun_tf.look_at(p, Vec3::Y);
    }
    if let Ok(mut moon_tf) = moon_q.single_mut() {
        moon_tf.translation = p - sun_dir * 185.0;
        moon_tf.look_at(p, Vec3::Y);
    }

    // Stars appear smoothly at night.
    for (star, mut tf, mut vis) in &mut star_q {
        if is_night {
            *vis = Visibility::Visible;
            tf.translation = p + star.dir * 210.0;
            let twinkle = 0.75 + 0.35 * (t * 2.4 + star.dir.x * 11.0).sin();
            tf.scale = Vec3::splat(twinkle);
        } else {
            *vis = Visibility::Hidden;
        }
    }

    // Aurora ribbons shimmer over SnowyPeaks at night.
    let show_aurora = is_night && biome == Biome::SnowyPeaks;
    for (ribbon, mut tf, mut vis) in &mut aurora_q {
        if show_aurora {
            *vis = Visibility::Visible;
            let wave = (t * 0.7 + ribbon.phase).sin() * 6.0;
            tf.translation = Vec3::new(p.x + ribbon.offset.x, ribbon.offset.y + wave, p.z + ribbon.offset.z);
            tf.rotation = Quat::from_rotation_y((t * 0.25 + ribbon.phase).sin() * 0.22);
        } else {
            *vis = Visibility::Hidden;
        }
    }

    // Drifting 3D voxel clouds wrapping seamlessly around the player.
    for (mut cloud, mut tf) in &mut cloud_q {
        cloud.local_offset.x += cloud.speed * dt;
        if cloud.local_offset.x > CLOUD_SPAN {
            cloud.local_offset.x -= CLOUD_SPAN * 2.0;
        }
        tf.translation = Vec3::new(
            p.x + cloud.local_offset.x,
            cloud.local_offset.y,
            p.z + cloud.local_offset.z,
        );
    }

    // Dynamic biome-aware precipitation particles.
    let active_precip = atm.weather != WeatherKind::Clear;
    let (mat_handle, speed_mult, scale_vec) = match (atm.weather, biome) {
        (WeatherKind::Snow, _) | (_, Biome::SnowyPeaks) => {
            (weather_mats.snow.clone(), 0.24, Vec3::new(2.2, 0.35, 2.2))
        }
        (_, Biome::Desert) => (weather_mats.sand.clone(), 0.55, Vec3::new(1.8, 0.25, 1.8)),
        (WeatherKind::Storm, _) => (weather_mats.rain.clone(), 1.45, Vec3::new(1.0, 1.4, 1.0)),
        _ => (weather_mats.rain.clone(), 1.0, Vec3::ONE),
    };

    for (mut drop, mut tf, mut vis, mut mat) in &mut drop_q {
        if !active_precip {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Visible;
        if mat.0 != mat_handle {
            mat.0 = mat_handle.clone();
        }
        drop.offset.y -= drop.fall_speed * speed_mult * dt;
        drop.offset.x += drop.drift.x * dt * if biome == Biome::Desert { 5.0 } else { 1.0 };
        drop.offset.z += drop.drift.y * dt;
        if drop.offset.y < -4.0 {
            drop.offset.y += WEATHER_HEIGHT;
        }
        if drop.offset.x > WEATHER_RADIUS {
            drop.offset.x -= WEATHER_RADIUS * 2.0;
        }
        if drop.offset.z > WEATHER_RADIUS {
            drop.offset.z -= WEATHER_RADIUS * 2.0;
        }
        tf.translation = p + drop.offset;
        tf.scale = scale_vec;
    }

    // Nighttime glowing fireflies in Forest / Swamp / Plains.
    let show_flies = is_night
        && atm.weather == WeatherKind::Clear
        && matches!(biome, Biome::Forest | Biome::Swamp | Biome::Plains);
    for (fly, mut tf, mut vis) in &mut fly_q {
        if show_flies {
            *vis = Visibility::Visible;
            let bob = Vec3::new(
                (t * 0.9 + fly.phase).sin() * 1.8,
                (t * 1.7 + fly.phase * 1.3).sin() * 0.9,
                (t * 0.8 + fly.phase * 0.7).cos() * 1.8,
            );
            tf.translation = p + fly.anchor_offset + bob;
            let pulse = 0.65 + 0.55 * (t * 4.2 + fly.phase).sin().abs();
            tf.scale = Vec3::splat(pulse);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// Plugin providing lighting, living sky, automated day/night cycle, clouds, and weather.
pub struct AtmospherePlugin;

impl Plugin for AtmospherePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AtmosphereState>()
            .init_resource::<LightingSettings>()
            .add_systems(Startup, setup_atmosphere)
            .add_systems(Update, handle_weather_shortcut.in_set(GameSet::Gameplay))
            .add_systems(
                Update,
                (
                    update_day_night_and_lighting,
                    lighting::apply_lighting_settings,
                    update_sky_and_weather_visuals,
                )
                    .chain()
                    .in_set(GameSet::Presentation),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_cycles_through_all_four_states() {
        let mut w = WeatherKind::Clear;
        w = w.next();
        assert_eq!(w, WeatherKind::Rain);
        w = w.next();
        assert_eq!(w, WeatherKind::Snow);
        w = w.next();
        assert_eq!(w, WeatherKind::Storm);
        w = w.next();
        assert_eq!(w, WeatherKind::Clear);
    }
}
