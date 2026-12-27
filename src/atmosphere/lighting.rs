//! Directional sunlight, ambient lighting, sky color blending, and distance fog synchronization.

use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;

use crate::player::PlayerCamera;
use crate::worldgen::WorldGenConfig;

/// Marker component attached to the main directional sun light.
#[derive(Component, Debug)]
pub struct SunLight;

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

/// Synchronizes directional sunlight, ambient light, clear color, and camera fog.
pub(super) fn apply_lighting_settings(
    lighting: Res<LightingSettings>,
    gen_config: Res<WorldGenConfig>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform), With<SunLight>>,
    mut fog_q: Query<&mut DistanceFog, With<PlayerCamera>>,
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
