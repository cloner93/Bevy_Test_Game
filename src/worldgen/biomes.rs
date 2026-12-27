//! Multi-biome climate sampling and continuous terrain height modifiers.

use bevy::prelude::Color;
use noise::{NoiseFn, Perlin};

/// Discoverable surface biomes across the procedural voxel world.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum Biome {
    Ocean,
    #[default]
    Plains,
    Forest,
    Desert,
    SnowyPeaks,
    Swamp,
}

impl Biome {
    /// Fixed ordering of all biomes for checklists and discovery tracking.
    pub const ALL: [Biome; 6] = [
        Biome::Plains,
        Biome::Forest,
        Biome::Desert,
        Biome::SnowyPeaks,
        Biome::Swamp,
        Biome::Ocean,
    ];

    /// Human-readable display name shown in HUD, compass, and discovery banners.
    pub const fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "Deep Ocean",
            Biome::Plains => "Plains",
            Biome::Forest => "Whispering Forest",
            Biome::Desert => "Sunscorched Desert",
            Biome::SnowyPeaks => "Snowy Peaks",
            Biome::Swamp => "Misty Swamp",
        }
    }

    /// Accent color used on UI badges, discovery toasts, and biome checklists.
    pub const fn accent_color(self) -> Color {
        match self {
            Biome::Ocean => Color::srgb(0.24, 0.56, 0.92),
            Biome::Plains => Color::srgb(0.45, 0.78, 0.32),
            Biome::Forest => Color::srgb(0.22, 0.60, 0.28),
            Biome::Desert => Color::srgb(0.92, 0.76, 0.38),
            Biome::SnowyPeaks => Color::srgb(0.84, 0.92, 1.0),
            Biome::Swamp => Color::srgb(0.44, 0.58, 0.42),
        }
    }

    /// Compact sRGB RGBA8 tint for map legends and checklist swatches.
    pub const fn map_tint_rgba8(self) -> [u8; 4] {
        match self {
            Biome::Ocean => [46, 118, 209, 255],
            Biome::Plains => [92, 174, 64, 255],
            Biome::Forest => [48, 128, 56, 255],
            Biome::Desert => [219, 204, 140, 255],
            Biome::SnowyPeaks => [232, 240, 250, 255],
            Biome::Swamp => [96, 118, 86, 255],
        }
    }
}

/// Raw climate fields and resolved [`Biome`] at a horizontal world column.
#[derive(Copy, Clone, Debug)]
pub struct BiomeSample {
    pub biome: Biome,
    pub temperature: f64,
    pub moisture: f64,
    pub continentalness: f64,
}

/// Deterministic Perlin climate sampler mapping `(wx, wz)` to biomes and height curves.
#[derive(Clone)]
pub struct BiomeSampler {
    temp: Perlin,
    moisture: Perlin,
    continentalness: Perlin,
}

impl BiomeSampler {
    pub fn new(seed: u32) -> Self {
        Self {
            temp: Perlin::new(seed.wrapping_add(10_007)),
            moisture: Perlin::new(seed.wrapping_add(20_011)),
            continentalness: Perlin::new(seed.wrapping_add(30_013)),
        }
    }

    /// Samples climate noise fields and classifies the biome at world `(wx, wz)`.
    #[inline]
    pub fn sample(&self, wx: i32, wz: i32) -> BiomeSample {
        let fx = wx as f64;
        let fz = wz as f64;

        let c_freq = 0.0032;
        let t_freq = 0.0028;

        let continentalness = self.continentalness.get([fx * c_freq, fz * c_freq]) * 0.78
            + self.continentalness.get([fx * c_freq * 2.1, fz * c_freq * 2.1]) * 0.22;
        let temperature = self.temp.get([fx * t_freq + 19.3, fz * t_freq - 7.1]) * 0.80
            + self.temp.get([fx * t_freq * 2.3, fz * t_freq * 2.3]) * 0.20;
        let moisture = self.moisture.get([fx * t_freq - 13.7, fz * t_freq + 29.5]) * 0.80
            + self.moisture.get([fx * t_freq * 2.2, fz * t_freq * 2.2]) * 0.20;

        let biome = if continentalness < -0.22 {
            Biome::Ocean
        } else if continentalness > 0.28 && temperature < 0.08 {
            Biome::SnowyPeaks
        } else if temperature > 0.24 && moisture < 0.05 {
            Biome::Desert
        } else if moisture > 0.22 && continentalness < 0.08 {
            Biome::Swamp
        } else if moisture > 0.02 {
            Biome::Forest
        } else {
            Biome::Plains
        };

        BiomeSample {
            biome,
            temperature,
            moisture,
            continentalness,
        }
    }

    /// Returns smoothly blended `(base_height_offset, amplitude_multiplier)` for terrain.
    ///
    /// Computing these continuously from climate fields avoids abrupt vertical cliffs
    /// along biome classification borders.
    #[inline]
    pub fn height_modifiers(&self, s: &BiomeSample) -> (f64, f64) {
        // Ocean basin pull-down when continentalness drops below ~ -0.10.
        let ocean_w = smoothstep(-0.08, -0.38, s.continentalness);
        // Mountain ridge rise when continentalness is high and temperature is cool.
        let mountain_w = smoothstep(0.18, 0.50, s.continentalness)
            * smoothstep(0.22, -0.12, s.temperature);
        // Swamp flattening near sea level.
        let swamp_w = smoothstep(0.12, 0.34, s.moisture)
            * smoothstep(0.16, -0.05, s.continentalness)
            * (1.0 - ocean_w);
        // Gentle desert dune dampening.
        let desert_w = smoothstep(0.14, 0.34, s.temperature)
            * smoothstep(0.14, -0.08, s.moisture)
            * (1.0 - ocean_w);

        let base_offset = -10.0 * ocean_w + 20.0 * mountain_w - 4.0 * swamp_w + 1.5 * desert_w;
        let amp_mult = 1.0 - 0.45 * ocean_w + 0.85 * mountain_w - 0.50 * swamp_w - 0.28 * desert_w;
        (base_offset, amp_mult.max(0.35))
    }
}

/// Smooth Hermite interpolation mapping `x` from `[edge0, edge1]` into `[0.0, 1.0]`.
#[inline]
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn biome_sampler_produces_multiple_biomes_across_world() {
        let sampler = BiomeSampler::new(42);
        let mut seen = HashSet::new();

        for z in (-1200..=1200).step_by(40) {
            for x in (-1200..=1200).step_by(40) {
                seen.insert(sampler.sample(x, z).biome);
            }
        }

        assert!(
            seen.len() >= 4,
            "expected at least 4 distinct biomes, found {seen:?}"
        );
    }

    #[test]
    fn height_modifiers_are_continuous_across_neighbors() {
        let sampler = BiomeSampler::new(42);
        let mut prev = sampler.height_modifiers(&sampler.sample(-200, 0)).0;
        let mut max_step = 0.0_f64;

        for x in -199..=200 {
            let cur = sampler.height_modifiers(&sampler.sample(x, 0)).0;
            max_step = max_step.max((cur - prev).abs());
            prev = cur;
        }

        assert!(
            max_step < 2.0,
            "expected smooth height modifiers, got max single-block step {max_step}"
        );
    }
}
