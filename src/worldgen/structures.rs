//! Deterministic cross-chunk landmarks and points of interest for exploration.

use bevy::prelude::*;

use crate::blocks::BlockId;
use crate::world::{CHUNK_SIZE_I32, ChunkData};
use crate::worldgen::biomes::Biome;

/// Horizontal spacing in world blocks between landmark candidate regions (`10x10` chunks).
pub const POI_REGION_SIZE: i32 = 160;

/// Maximum horizontal radius in blocks touched by any stamped landmark or settlement.
pub const LANDMARK_MAX_RADIUS: i32 = 22;

/// Distinct discoverable structure and settlement archetypes.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum LandmarkKind {
    AncientWatchtower,
    DesertPyramid,
    MountainShrine,
    SunkenRuins,
    CrystalSinkhole,
    ForestCabin,
    CoastalLighthouse,
    AbandonedMineshaft,
    SunkenShipwreck,
    Village,
    Town,
    StoneBridge,
    MountainCamp,
}

impl LandmarkKind {
    /// Short display label describing the structure or settlement type.
    pub const fn label(self) -> &'static str {
        match self {
            LandmarkKind::AncientWatchtower => "Ancient Watchtower",
            LandmarkKind::DesertPyramid => "Desert Pyramid",
            LandmarkKind::MountainShrine => "Mountain Shrine",
            LandmarkKind::SunkenRuins => "Sunken Ruins",
            LandmarkKind::CrystalSinkhole => "Crystal Sinkhole",
            LandmarkKind::ForestCabin => "Forest Cabin",
            LandmarkKind::CoastalLighthouse => "Coastal Lighthouse",
            LandmarkKind::AbandonedMineshaft => "Abandoned Mineshaft",
            LandmarkKind::SunkenShipwreck => "Sunken Shipwreck",
            LandmarkKind::Village => "Village",
            LandmarkKind::Town => "Walled Town",
            LandmarkKind::StoneBridge => "Stone Bridge",
            LandmarkKind::MountainCamp => "Mountain Camp",
        }
    }
}

/// Metadata describing a deterministic procedural landmark in a region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landmark {
    pub region: IVec2,
    pub kind: LandmarkKind,
    pub name: String,
    pub position: IVec3,
    pub biome: Biome,
}

const PREFIXES: [&str; 12] = [
    "Northcrest",
    "Sunstone",
    "Frostpeak",
    "Whispering",
    "Verdant",
    "Amber",
    "Ironveil",
    "Azure",
    "Highreach",
    "Stormward",
    "Starfall",
    "Ashen",
];

const WATCHTOWER_SUFFIXES: [&str; 3] = ["Watchtower", "Lookout", "Spire"];
const PYRAMID_SUFFIXES: [&str; 3] = ["Pyramid", "Ziggurat", "Vault"];
const SHRINE_SUFFIXES: [&str; 3] = ["Shrine", "Sanctum", "Altar"];
const RUINS_SUFFIXES: [&str; 3] = ["Ruins", "Archway", "Courtyard"];
const SINKHOLE_SUFFIXES: [&str; 3] = ["Sinkhole", "Grotto", "Cavern"];
const CABIN_SUFFIXES: [&str; 3] = ["Cabin", "Lodge", "Homestead"];
const LIGHTHOUSE_SUFFIXES: [&str; 3] = ["Lighthouse", "Beacon", "Harbor"];
const MINESHAFT_SUFFIXES: [&str; 3] = ["Mineshaft", "Quarry", "Excavation"];
const SHIPWRECK_SUFFIXES: [&str; 3] = ["Shipwreck", "Galleon", "Schooner"];
const VILLAGE_SUFFIXES: [&str; 3] = ["Village", "Hamlet", "Crossing"];
const TOWN_SUFFIXES: [&str; 3] = ["Town", "Citadel", "Market"];
const BRIDGE_SUFFIXES: [&str; 3] = ["Bridge", "Span", "Viaduct"];
const CAMP_SUFFIXES: [&str; 3] = ["Basecamp", "Outpost", "Encampment"];

/// Computes the deterministic landmark inside `region`, if one spawns there.
pub fn landmark_for_region<F>(
    region: IVec2,
    seed: u32,
    sea_level: i32,
    sample_col: F,
) -> Option<Landmark>
where
    F: Fn(i32, i32) -> (i32, Biome),
{
    let hash = region_hash(region.x, region.y, seed);

    // Guarantee nearby landmarks plus a Village (0, 1) and Town (-1, 0) for immediate discovery.
    let guaranteed = matches!(
        (region.x, region.y),
        (1, 0) | (0, -1) | (0, 1) | (-1, 0)
    );
    if !guaranteed && hash.is_multiple_of(4) {
        return None;
    }

    let span = (POI_REGION_SIZE - 56) as u64; // [28, 132) inside the 160-block region.
    let ox = 28 + ((hash >> 8) % span) as i32;
    let oz = 28 + ((hash >> 20) % span) as i32;
    let wx = region.x * POI_REGION_SIZE + ox;
    let wz = region.y * POI_REGION_SIZE + oz;

    // Keep the immediate spawn clearing free of obstructing structures.
    let dx_spawn = wx - 8;
    let dz_spawn = wz - 8;
    if dx_spawn * dx_spawn + dz_spawn * dz_spawn < 40 * 40 {
        return None;
    }

    let (surface_y, biome) = sample_col(wx, wz);

    let kind = if region == IVec2::new(0, 1) {
        LandmarkKind::Village
    } else if region == IVec2::new(-1, 0) {
        LandmarkKind::Town
    } else {
        match biome {
            Biome::Desert => match (hash >> 32) % 6 {
                0 => LandmarkKind::Town,
                1 => LandmarkKind::CrystalSinkhole,
                2 => LandmarkKind::AbandonedMineshaft,
                _ => LandmarkKind::DesertPyramid,
            },
            Biome::SnowyPeaks => match (hash >> 32) % 3 {
                0 => LandmarkKind::MountainCamp,
                1 => LandmarkKind::AbandonedMineshaft,
                _ => LandmarkKind::MountainShrine,
            },
            Biome::Ocean => match (hash >> 32) % 3 {
                0 => LandmarkKind::CoastalLighthouse,
                1 => LandmarkKind::SunkenShipwreck,
                _ => LandmarkKind::SunkenRuins,
            },
            Biome::Swamp => match (hash >> 32) % 3 {
                0 => LandmarkKind::StoneBridge,
                1 => LandmarkKind::ForestCabin,
                _ => LandmarkKind::SunkenRuins,
            },
            Biome::Forest => match (hash >> 32) % 6 {
                0 => LandmarkKind::Village,
                1 => LandmarkKind::ForestCabin,
                2 => LandmarkKind::AbandonedMineshaft,
                3 => LandmarkKind::StoneBridge,
                4 => LandmarkKind::CrystalSinkhole,
                _ => LandmarkKind::AncientWatchtower,
            },
            Biome::Plains => match (hash >> 32) % 6 {
                0 => LandmarkKind::Village,
                1 => LandmarkKind::Town,
                2 => LandmarkKind::ForestCabin,
                3 => LandmarkKind::StoneBridge,
                4 => LandmarkKind::CrystalSinkhole,
                _ => LandmarkKind::AncientWatchtower,
            },
        }
    };

    let prefix = PREFIXES[((hash >> 40) as usize) % PREFIXES.len()];
    let suffix_idx = ((hash >> 48) as usize) % 3;
    let suffix = match kind {
        LandmarkKind::AncientWatchtower => WATCHTOWER_SUFFIXES[suffix_idx],
        LandmarkKind::DesertPyramid => PYRAMID_SUFFIXES[suffix_idx],
        LandmarkKind::MountainShrine => SHRINE_SUFFIXES[suffix_idx],
        LandmarkKind::SunkenRuins => RUINS_SUFFIXES[suffix_idx],
        LandmarkKind::CrystalSinkhole => SINKHOLE_SUFFIXES[suffix_idx],
        LandmarkKind::ForestCabin => CABIN_SUFFIXES[suffix_idx],
        LandmarkKind::CoastalLighthouse => LIGHTHOUSE_SUFFIXES[suffix_idx],
        LandmarkKind::AbandonedMineshaft => MINESHAFT_SUFFIXES[suffix_idx],
        LandmarkKind::SunkenShipwreck => SHIPWRECK_SUFFIXES[suffix_idx],
        LandmarkKind::Village => VILLAGE_SUFFIXES[suffix_idx],
        LandmarkKind::Town => TOWN_SUFFIXES[suffix_idx],
        LandmarkKind::StoneBridge => BRIDGE_SUFFIXES[suffix_idx],
        LandmarkKind::MountainCamp => CAMP_SUFFIXES[suffix_idx],
    };

    let base_y = match kind {
        LandmarkKind::SunkenRuins | LandmarkKind::CoastalLighthouse => surface_y.max(sea_level),
        LandmarkKind::SunkenShipwreck => surface_y.min(sea_level - 2),
        _ => surface_y.max(sea_level + 1),
    };

    Some(Landmark {
        region,
        kind,
        name: format!("{prefix} {suffix}"),
        position: IVec3::new(wx, base_y, wz),
        biome,
    })
}

/// Stamps any voxels of `landmark` that fall within `chunk_pos`.
///
/// Works seamlessly across chunk boundaries because out-of-chunk writes are clipped.
pub fn stamp_landmark_into_chunk(landmark: &Landmark, chunk: &mut ChunkData, chunk_pos: IVec3) {
    let origin = IVec3::new(
        chunk_pos.x * CHUNK_SIZE_I32,
        chunk_pos.y * CHUNK_SIZE_I32,
        chunk_pos.z * CHUNK_SIZE_I32,
    );
    let c = landmark.position;

    // Fast horizontal reject before iterating structure loops.
    if c.x + LANDMARK_MAX_RADIUS < origin.x
        || c.x - LANDMARK_MAX_RADIUS >= origin.x + CHUNK_SIZE_I32
        || c.z + LANDMARK_MAX_RADIUS < origin.z
        || c.z - LANDMARK_MAX_RADIUS >= origin.z + CHUNK_SIZE_I32
    {
        return;
    }

    match landmark.kind {
        LandmarkKind::AncientWatchtower => stamp_watchtower(chunk, origin, c),
        LandmarkKind::DesertPyramid => stamp_desert_pyramid(chunk, origin, c),
        LandmarkKind::MountainShrine => stamp_mountain_shrine(chunk, origin, c),
        LandmarkKind::SunkenRuins => stamp_sunken_ruins(chunk, origin, c),
        LandmarkKind::CrystalSinkhole => stamp_crystal_sinkhole(chunk, origin, c),
        LandmarkKind::ForestCabin => stamp_forest_cabin(chunk, origin, c),
        LandmarkKind::CoastalLighthouse => stamp_coastal_lighthouse(chunk, origin, c),
        LandmarkKind::AbandonedMineshaft => stamp_abandoned_mineshaft(chunk, origin, c),
        LandmarkKind::SunkenShipwreck => stamp_sunken_shipwreck(chunk, origin, c),
        LandmarkKind::Village => stamp_village(chunk, origin, c),
        LandmarkKind::Town => stamp_town(chunk, origin, c),
        LandmarkKind::StoneBridge => stamp_stone_bridge(chunk, origin, c),
        LandmarkKind::MountainCamp => stamp_mountain_camp(chunk, origin, c),
    }
}

#[inline]
fn set_world(chunk: &mut ChunkData, origin: IVec3, wx: i32, wy: i32, wz: i32, block: BlockId) {
    let lx = wx - origin.x;
    let ly = wy - origin.y;
    let lz = wz - origin.z;
    if (0..CHUNK_SIZE_I32).contains(&lx)
        && (0..CHUNK_SIZE_I32).contains(&ly)
        && (0..CHUNK_SIZE_I32).contains(&lz)
    {
        chunk.set(lx as usize, ly as usize, lz as usize, block);
    }
}

fn stamp_watchtower(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // 7x7 foundation extending 4 blocks down so it never floats on hillsides.
    for dy in -4_i32..=0 {
        for dz in -3_i32..=3 {
            for dx in -3_i32..=3 {
                let block = if dy == 0 && (dx.abs() == 3 || dz.abs() == 3) {
                    BlockId::MOSS_STONE
                } else {
                    BlockId::RUIN_BRICK
                };
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, block);
            }
        }
    }

    // Hollow 5x5 tower walls, 13 blocks tall, with N/S arched doorways and upper windows.
    for dy in 1_i32..=12 {
        for dz in -2_i32..=2 {
            for dx in -2_i32..=2 {
                let on_wall = dx.abs() == 2 || dz.abs() == 2;
                if !on_wall {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                    continue;
                }

                // 2-wide doorways on N/S walls at ground level.
                let is_door = dz.abs() == 2 && (dx == 0 || dx == -1) && dy <= 3;
                // Windows on upper floors.
                let is_window = (dy == 6 || dy == 10) && (dx == 0 || dz == 0);
                if is_door || is_window {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                } else {
                    let block = if (dx + dy + dz).rem_euclid(5) == 0 {
                        BlockId::MOSS_STONE
                    } else {
                        BlockId::RUIN_BRICK
                    };
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, block);
                }
            }
        }
    }

    // Interior wood floor platforms and stepping blocks.
    for &floor_y in &[4, 8] {
        for dz in -1..=1 {
            for dx in -1..=1 {
                if !(dx == 1 && dz == 1) {
                    set_world(chunk, origin, c.x + dx, c.y + floor_y, c.z + dz, BlockId::WOOD);
                }
            }
        }
    }
    for dy in 1..=11 {
        let step_dx = match dy % 4 {
            0 => 1,
            1 => 1,
            2 => -1,
            _ => -1,
        };
        let step_dz = match dy % 4 {
            0 => 1,
            1 => -1,
            2 => -1,
            _ => 1,
        };
        set_world(chunk, origin, c.x + step_dx, c.y + dy, c.z + step_dz, BlockId::WOOD);
    }

    // Crenellated parapet roof at y = 13..=14.
    for dz in -3..=3 {
        for dx in -3..=3 {
            set_world(chunk, origin, c.x + dx, c.y + 13, c.z + dz, BlockId::RUIN_BRICK);
            let on_rim = dx.abs() == 3 || dz.abs() == 3;
            if on_rim && (dx + dz).rem_euclid(2) == 0 {
                set_world(chunk, origin, c.x + dx, c.y + 14, c.z + dz, BlockId::RUIN_BRICK);
            }
        }
    }

    // Glowing lantern spire atop the tower.
    set_world(chunk, origin, c.x, c.y + 14, c.z, BlockId::CRYSTAL);
    set_world(chunk, origin, c.x, c.y + 15, c.z, BlockId::BEACON_CORE);
    set_world(chunk, origin, c.x, c.y + 16, c.z, BlockId::CRYSTAL);
}

fn stamp_desert_pyramid(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Solid sandstone foundation below base level.
    for dy in -4..=-1 {
        for dz in -5..=5 {
            for dx in -5..=5 {
                set_world(
                    chunk,
                    origin,
                    c.x + dx,
                    c.y + dy,
                    c.z + dz,
                    BlockId::SANDSTONE,
                );
            }
        }
    }

    // 6-layer stepped pyramid (11x11 down to 1x1).
    for layer in 0_i32..=5 {
        let r = 5 - layer;
        for dz in -r..=r {
            for dx in -r..=r {
                let inside_chamber = (0..=2).contains(&layer) && dx.abs() <= 2 && dz.abs() <= 2;
                let block = if inside_chamber {
                    BlockId::AIR
                } else {
                    BlockId::SANDSTONE
                };
                set_world(chunk, origin, c.x + dx, c.y + layer, c.z + dz, block);
            }
        }
    }

    // East entrance tunnel opening into the treasure chamber.
    for dy in 0..=2 {
        for dx in 2..=5 {
            set_world(chunk, origin, c.x + dx, c.y + dy, c.z, BlockId::AIR);
        }
    }

    // Interior gold pedestal + crystal relic, and radiant apex.
    set_world(chunk, origin, c.x, c.y, c.z, BlockId::GOLD_ORE);
    set_world(chunk, origin, c.x, c.y + 1, c.z, BlockId::CRYSTAL);
    set_world(chunk, origin, c.x, c.y + 6, c.z, BlockId::BEACON_CORE);
}

fn stamp_mountain_shrine(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // 9x9 terraced dais with foundation.
    for dy in -4_i32..=0 {
        for dz in -4_i32..=4 {
            for dx in -4_i32..=4 {
                let block = if dy == 0 && (dx.abs() <= 1 && dz.abs() <= 1) {
                    BlockId::ICE
                } else {
                    BlockId::RUIN_BRICK
                };
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, block);
            }
        }
    }

    // Clear central airspace.
    for dy in 1..=7 {
        for dz in -3..=3 {
            for dx in -3..=3 {
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
            }
        }
    }

    // Four corner pillars with connecting lintel beams and snow caps.
    for &px in &[-3, 3] {
        for &pz in &[-3, 3] {
            for dy in 1..=6 {
                let b = if dy == 3 {
                    BlockId::ICE
                } else {
                    BlockId::RUIN_BRICK
                };
                set_world(chunk, origin, c.x + px, c.y + dy, c.z + pz, b);
            }
            set_world(chunk, origin, c.x + px, c.y + 7, c.z + pz, BlockId::SNOW);
        }
    }
    for d in -3..=3 {
        for &edge in &[-3, 3] {
            set_world(chunk, origin, c.x + d, c.y + 6, c.z + edge, BlockId::RUIN_BRICK);
            set_world(chunk, origin, c.x + edge, c.y + 6, c.z + d, BlockId::RUIN_BRICK);
            set_world(chunk, origin, c.x + d, c.y + 7, c.z + edge, BlockId::SNOW);
            set_world(chunk, origin, c.x + edge, c.y + 7, c.z + d, BlockId::SNOW);
        }
    }

    // Central crystal altar and beacon core.
    set_world(chunk, origin, c.x, c.y + 1, c.z, BlockId::RUIN_BRICK);
    set_world(chunk, origin, c.x, c.y + 2, c.z, BlockId::CRYSTAL);
    set_world(chunk, origin, c.x, c.y + 3, c.z, BlockId::BEACON_CORE);
    set_world(chunk, origin, c.x, c.y + 4, c.z, BlockId::CRYSTAL);
}

fn stamp_sunken_ruins(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // 9x9 mossy courtyard reaching down into seabed/swamp floor.
    for dy in -5_i32..=1 {
        for dz in -4_i32..=4 {
            for dx in -4_i32..=4 {
                let block = if dy == 1 && (dx.abs() <= 2 && dz.abs() <= 2) {
                    BlockId::AIR
                } else if (dx + dy + dz).rem_euclid(3) == 0 {
                    BlockId::MOSS_STONE
                } else {
                    BlockId::RUIN_BRICK
                };
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, block);
            }
        }
    }

    // Broken perimeter columns of varying heights.
    let pillars: [(i32, i32, i32); 4] = [(-3, -3, 5), (3, -3, 3), (-3, 3, 4), (3, 3, 6)];
    for (px, pz, h) in pillars {
        for dy in 1..=h {
            let b = if dy == 2 {
                BlockId::MOSS_STONE
            } else {
                BlockId::RUIN_BRICK
            };
            set_world(chunk, origin, c.x + px, c.y + dy, c.z + pz, b);
        }
    }

    // Central weathered stone arch.
    for dy in 1..=4 {
        set_world(chunk, origin, c.x - 2, c.y + dy, c.z, BlockId::RUIN_BRICK);
        set_world(chunk, origin, c.x + 2, c.y + dy, c.z, BlockId::RUIN_BRICK);
    }
    for dx in -2..=2 {
        set_world(chunk, origin, c.x + dx, c.y + 5, c.z, BlockId::MOSS_STONE);
    }

    // Central submerged-temple relic.
    set_world(chunk, origin, c.x, c.y + 1, c.z, BlockId::RUIN_BRICK);
    set_world(chunk, origin, c.x, c.y + 2, c.z, BlockId::CRYSTAL);
    set_world(chunk, origin, c.x, c.y + 3, c.z, BlockId::BEACON_CORE);
}

fn stamp_crystal_sinkhole(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Carve a rocky circular crater ~14 blocks deep with an expanded crystal grotto at the bottom.
    for dy in -14..=3 {
        let radius_sq = if dy >= -6 {
            20 // ~4.5 radius shaft
        } else if dy >= -11 {
            34 // wider underground grotto chamber
        } else {
            22
        };

        for dz in -6..=6 {
            for dx in -6..=6 {
                let d2 = dx * dx + dz * dz;
                if d2 <= radius_sq {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                } else if (-13..=-7).contains(&dy) && d2 <= radius_sq + 10 {
                    // Line the grotto wall with stone, gold veins, and glowing crystals.
                    let h = region_hash(c.x + dx, c.z + dz, (c.y + dy) as u32);
                    let block = if h.is_multiple_of(5) {
                        BlockId::CRYSTAL
                    } else if h.is_multiple_of(7) {
                        BlockId::GOLD_ORE
                    } else {
                        BlockId::MOSS_STONE
                    };
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, block);
                }
            }
        }
    }

    // Grotto floor crystal pedestal.
    for dz in -2_i32..=2 {
        for dx in -2_i32..=2 {
            let block = if dx == 0 && dz == 0 {
                BlockId::CRYSTAL
            } else if dx.abs() <= 1 && dz.abs() <= 1 {
                BlockId::MOSS_STONE
            } else {
                BlockId::STONE
            };
            set_world(chunk, origin, c.x + dx, c.y - 14, c.z + dz, block);
        }
    }
    set_world(chunk, origin, c.x, c.y - 13, c.z, BlockId::CRYSTAL);
    set_world(chunk, origin, c.x, c.y - 12, c.z, BlockId::BEACON_CORE);

    // Surface rim obelisk so explorers spot the sinkhole from afar.
    for dy in -2..=4 {
        set_world(chunk, origin, c.x + 5, c.y + dy, c.z, BlockId::RUIN_BRICK);
    }
    set_world(chunk, origin, c.x + 5, c.y + 5, c.z, BlockId::BEACON_CORE);
    set_world(chunk, origin, c.x + 5, c.y + 6, c.z, BlockId::CRYSTAL);
}

fn stamp_forest_cabin(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Stone & plank foundation.
    for dy in -3_i32..=0 {
        for dz in -3_i32..=3 {
            for dx in -3_i32..=3 {
                let b = if dy == 0 {
                    BlockId::PLANKS
                } else {
                    BlockId::MOSS_STONE
                };
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, b);
            }
        }
    }
    // Timber walls with front door and windows.
    for dy in 1_i32..=4 {
        for dz in -3_i32..=3 {
            for dx in -3_i32..=3 {
                let on_wall = dx.abs() == 3 || dz.abs() == 3;
                if !on_wall {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                    continue;
                }
                let is_corner = dx.abs() == 3 && dz.abs() == 3;
                let is_door = dz == 3 && dx == 0 && dy <= 2;
                let is_window = dy == 2 && ((dx.abs() == 3 && dz == 0) || (dz == -3 && dx == 0));
                if is_door || is_window {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                } else if is_corner {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::WOOD);
                } else {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::PLANKS);
                }
            }
        }
    }
    // Pitched gabled roof.
    for layer in 0_i32..=3 {
        let r = 4 - layer;
        for dz in -4_i32..=4 {
            for dx in -r..=r {
                set_world(
                    chunk,
                    origin,
                    c.x + dx,
                    c.y + 5 + layer,
                    c.z + dz,
                    BlockId::SPRUCE_WOOD,
                );
            }
        }
    }
    // Warm porch & interior lanterns.
    set_world(chunk, origin, c.x, c.y + 3, c.z, BlockId::LANTERN);
    set_world(chunk, origin, c.x + 2, c.y + 1, c.z + 4, BlockId::LANTERN);
    set_world(chunk, origin, c.x, c.y + 9, c.z, BlockId::BEACON_CORE);
}

fn stamp_coastal_lighthouse(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Stone quay foundation.
    for dy in -6_i32..=0 {
        for dz in -3_i32..=3 {
            for dx in -3_i32..=3 {
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::RUIN_BRICK);
            }
        }
    }
    // Tall striped lighthouse shaft (16 blocks tall).
    for dy in 1_i32..=15 {
        let stripe = if (dy / 3) % 2 == 0 {
            BlockId::SNOW
        } else {
            BlockId::RED_SAND
        };
        for dz in -2_i32..=2 {
            for dx in -2_i32..=2 {
                if dx.abs() == 2 && dz.abs() == 2 {
                    continue;
                }
                let on_wall = dx.abs() == 2 || dz.abs() == 2;
                let is_door = dz == 2 && dx == 0 && dy <= 2;
                if !on_wall || is_door {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                } else {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, stripe);
                }
            }
        }
    }
    // Lantern gallery deck & radiant beacon crown.
    for dz in -3_i32..=3 {
        for dx in -3_i32..=3 {
            set_world(chunk, origin, c.x + dx, c.y + 16, c.z + dz, BlockId::RUIN_BRICK);
        }
    }
    for dy in 17_i32..=19 {
        for dz in -1_i32..=1 {
            for dx in -1_i32..=1 {
                let b = if dx == 0 && dz == 0 {
                    BlockId::BEACON_CORE
                } else {
                    BlockId::LANTERN
                };
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, b);
            }
        }
    }
    for dz in -2_i32..=2 {
        for dx in -2_i32..=2 {
            set_world(chunk, origin, c.x + dx, c.y + 20, c.z + dz, BlockId::BASALT);
        }
    }
}

fn stamp_abandoned_mineshaft(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Timber-framed horizontal tunnel with minecart rail tracks & lanterns.
    for dx in -6_i32..=6 {
        for dy in 0_i32..=3 {
            for dz in -2_i32..=2 {
                let is_frame = dx.rem_euclid(4) == 0 && (dz.abs() == 2 || dy == 3);
                if is_frame {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::WOOD);
                } else if dy == 0 && dz == 0 {
                    set_world(
                        chunk,
                        origin,
                        c.x + dx,
                        c.y + dy,
                        c.z + dz,
                        BlockId::RAIL_TRACK,
                    );
                } else if dz.abs() <= 1 && dy <= 2 {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                }
            }
        }
        // Solid plank floor beneath rail.
        for dz in -2_i32..=2 {
            set_world(chunk, origin, c.x + dx, c.y - 1, c.z + dz, BlockId::PLANKS);
        }
        if dx.rem_euclid(4) == 0 {
            set_world(chunk, origin, c.x + dx, c.y + 2, c.z - 1, BlockId::LANTERN);
        }
    }
    // Exposed ore vein & beacon marker at entrance.
    set_world(chunk, origin, c.x + 6, c.y + 1, c.z + 2, BlockId::IRON_ORE);
    set_world(chunk, origin, c.x + 6, c.y + 2, c.z + 2, BlockId::GOLD_ORE);
    set_world(chunk, origin, c.x - 6, c.y + 4, c.z, BlockId::BEACON_CORE);
}

fn stamp_sunken_shipwreck(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Wooden ship hull resting on the ocean floor.
    for dx in -5_i32..=5 {
        let half_w = if dx.abs() >= 4 { 1 } else { 2 };
        for dz in -half_w..=half_w {
            set_world(chunk, origin, c.x + dx, c.y, c.z + dz, BlockId::PLANKS);
            if dz.abs() == half_w || dx.abs() == 5 {
                set_world(chunk, origin, c.x + dx, c.y + 1, c.z + dz, BlockId::WOOD);
                set_world(chunk, origin, c.x + dx, c.y + 2, c.z + dz, BlockId::PLANKS);
            }
        }
    }
    // Tall broken mast + treasure chest blocks inside hull.
    for dy in 1_i32..=9 {
        set_world(chunk, origin, c.x, c.y + dy, c.z, BlockId::SPRUCE_WOOD);
    }
    for dz in -2_i32..=2 {
        set_world(chunk, origin, c.x, c.y + 7, c.z + dz, BlockId::PLANKS);
    }
    set_world(chunk, origin, c.x + 2, c.y + 1, c.z, BlockId::GOLD_ORE);
    set_world(chunk, origin, c.x - 2, c.y + 1, c.z, BlockId::DIAMOND_ORE);
    set_world(chunk, origin, c.x, c.y + 10, c.z, BlockId::BEACON_CORE);
}

fn stamp_cottage(chunk: &mut ChunkData, origin: IVec3, base: IVec3, roof_block: BlockId) {
    for dy in -3_i32..=0 {
        for dz in -3_i32..=3 {
            for dx in -3_i32..=3 {
                let b = if dy == 0 {
                    BlockId::PLANKS
                } else {
                    BlockId::RUIN_BRICK
                };
                set_world(chunk, origin, base.x + dx, base.y + dy, base.z + dz, b);
            }
        }
    }
    for dy in 1_i32..=4 {
        for dz in -3_i32..=3 {
            for dx in -3_i32..=3 {
                let on_wall = dx.abs() == 3 || dz.abs() == 3;
                if !on_wall {
                    set_world(chunk, origin, base.x + dx, base.y + dy, base.z + dz, BlockId::AIR);
                    continue;
                }
                let is_door = dz == 3 && dx == 0 && dy <= 2;
                let is_win = dy == 2 && (dx == 0 || dz == 0);
                if is_door || is_win {
                    set_world(chunk, origin, base.x + dx, base.y + dy, base.z + dz, BlockId::AIR);
                } else if dx.abs() == 3 && dz.abs() == 3 {
                    set_world(chunk, origin, base.x + dx, base.y + dy, base.z + dz, BlockId::WOOD);
                } else {
                    set_world(chunk, origin, base.x + dx, base.y + dy, base.z + dz, BlockId::PLANKS);
                }
            }
        }
    }
    for layer in 0_i32..=3 {
        let r = 4 - layer;
        for dz in -4_i32..=4 {
            for dx in -r..=r {
                set_world(
                    chunk,
                    origin,
                    base.x + dx,
                    base.y + 5 + layer,
                    base.z + dz,
                    roof_block,
                );
            }
        }
    }
    set_world(chunk, origin, base.x, base.y + 1, base.z, BlockId::LANTERN);
    set_world(chunk, origin, base.x + 2, base.y + 1, base.z + 4, BlockId::LANTERN);
}

fn stamp_village(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Leveled gravel crossroads and central village square.
    for dz in -15_i32..=15 {
        for dx in -15_i32..=15 {
            let on_road = dx.abs() <= 2 || dz.abs() <= 2;
            if on_road {
                for dy in -3_i32..=-1 {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::DIRT);
                }
                set_world(chunk, origin, c.x + dx, c.y, c.z + dz, BlockId::GRAVEL);
                for dy in 1_i32..=4 {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                }
            }
        }
    }

    // Central stone village well with water & lantern roof.
    for dz in -2_i32..=2 {
        for dx in -2_i32..=2 {
            let rim = dx.abs() == 2 || dz.abs() == 2;
            set_world(
                chunk,
                origin,
                c.x + dx,
                c.y + 1,
                c.z + dz,
                if rim { BlockId::RUIN_BRICK } else { BlockId::WATER },
            );
        }
    }
    for &px in &[-2_i32, 2] {
        for &pz in &[-2_i32, 2] {
            for dy in 2_i32..=4 {
                set_world(chunk, origin, c.x + px, c.y + dy, c.z + pz, BlockId::WOOD);
            }
        }
    }
    for dz in -2_i32..=2 {
        for dx in -2_i32..=2 {
            set_world(chunk, origin, c.x + dx, c.y + 5, c.z + dz, BlockId::PLANKS);
        }
    }
    set_world(chunk, origin, c.x, c.y + 4, c.z, BlockId::LANTERN);
    set_world(chunk, origin, c.x, c.y + 6, c.z, BlockId::BEACON_CORE);

    // Three cozy village cottages around the crossroads.
    stamp_cottage(chunk, origin, c + IVec3::new(-9, 0, -9), BlockId::SPRUCE_WOOD);
    stamp_cottage(chunk, origin, c + IVec3::new(9, 0, -9), BlockId::WOOD);
    stamp_cottage(chunk, origin, c + IVec3::new(-9, 0, 9), BlockId::BIRCH_WOOD);

    // Flower garden plot in the SE quadrant.
    for dz in 5_i32..=11 {
        for dx in 5_i32..=11 {
            set_world(chunk, origin, c.x + dx, c.y, c.z + dz, BlockId::GRASS);
            let border = dx == 5 || dx == 11 || dz == 5 || dz == 11;
            let b = if border {
                BlockId::WOOD
            } else if (dx + dz) % 2 == 0 {
                BlockId::RED_FLOWER
            } else {
                BlockId::YELLOW_FLOWER
            };
            set_world(chunk, origin, c.x + dx, c.y + 1, c.z + dz, b);
        }
    }
}

fn stamp_town(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Paved town courtyard & perimeter stone walls with 4 corner bastions & gates.
    for dz in -19_i32..=19 {
        for dx in -19_i32..=19 {
            let on_wall = dx.abs() == 19 || dz.abs() == 19;
            let on_street = dx.abs() <= 3 || dz.abs() <= 3;
            let is_gate = on_wall && (dx.abs() <= 2 || dz.abs() <= 2);

            if on_street || on_wall {
                for dy in -4_i32..=-1 {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::STONE);
                }
                set_world(chunk, origin, c.x + dx, c.y, c.z + dz, BlockId::RUIN_BRICK);
            }
            if on_wall && !is_gate {
                for dy in 1_i32..=5 {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::RUIN_BRICK);
                }
                if (dx + dz).rem_euclid(2) == 0 {
                    set_world(chunk, origin, c.x + dx, c.y + 6, c.z + dz, BlockId::RUIN_BRICK);
                }
            }
        }
    }

    // Four corner watch bastions with lanterns.
    for &bx in &[-19_i32, 19] {
        for &bz in &[-19_i32, 19] {
            for dy in 1_i32..=8 {
                for dz in -1_i32..=1 {
                    for dx in -1_i32..=1 {
                        set_world(chunk, origin, c.x + bx + dx, c.y + dy, c.z + bz + dz, BlockId::RUIN_BRICK);
                    }
                }
            }
            set_world(chunk, origin, c.x + bx, c.y + 9, c.z + bz, BlockId::LANTERN);
        }
    }

    // Central Town Hall & Clocktower rising in the middle plaza.
    for dy in 1_i32..=13 {
        let r: i32 = if dy <= 7 { 4 } else { 2 };
        for dz in -r..=r {
            for dx in -r..=r {
                let wall = dx.abs() == r || dz.abs() == r;
                let door = dy <= 3 && dz.abs() == r && dx == 0;
                if wall && !door {
                    let b = if dy == 10 && (dx == 0 || dz == 0) {
                        BlockId::GOLD_ORE
                    } else {
                        BlockId::RUIN_BRICK
                    };
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, b);
                } else {
                    set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::AIR);
                }
            }
        }
    }
    set_world(chunk, origin, c.x, c.y + 14, c.z, BlockId::BEACON_CORE);
    set_world(chunk, origin, c.x, c.y + 15, c.z, BlockId::LANTERN);

    // Four townhouses in the town quadrants.
    stamp_cottage(chunk, origin, c + IVec3::new(-11, 0, -11), BlockId::SPRUCE_WOOD);
    stamp_cottage(chunk, origin, c + IVec3::new(11, 0, -11), BlockId::SANDSTONE);
    stamp_cottage(chunk, origin, c + IVec3::new(-11, 0, 11), BlockId::WOOD);
    stamp_cottage(chunk, origin, c + IVec3::new(11, 0, 11), BlockId::BIRCH_WOOD);
}

fn stamp_stone_bridge(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Arched stone bridge spanning 17 blocks with railings and lanterns.
    for dx in -8_i32..=8 {
        let arch_y = 2 - (dx.abs() / 4);
        for dz in -2_i32..=2 {
            set_world(chunk, origin, c.x + dx, c.y + arch_y, c.z + dz, BlockId::RUIN_BRICK);
            if dz.abs() == 2 {
                set_world(chunk, origin, c.x + dx, c.y + arch_y + 1, c.z + dz, BlockId::MOSS_STONE);
            } else {
                for dy in 1_i32..=3 {
                    set_world(chunk, origin, c.x + dx, c.y + arch_y + dy, c.z + dz, BlockId::AIR);
                }
            }
        }
        if dx.abs() == 8 || dx == 0 {
            for dy in -5_i32..arch_y {
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z - 2, BlockId::RUIN_BRICK);
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + 2, BlockId::RUIN_BRICK);
            }
            set_world(chunk, origin, c.x + dx, c.y + arch_y + 2, c.z - 2, BlockId::LANTERN);
            set_world(chunk, origin, c.x + dx, c.y + arch_y + 2, c.z + 2, BlockId::LANTERN);
        }
    }
    set_world(chunk, origin, c.x, c.y + 5, c.z - 2, BlockId::BEACON_CORE);
}

fn stamp_mountain_camp(chunk: &mut ChunkData, origin: IVec3, c: IVec3) {
    // Leveled stone basecamp terrace.
    for dy in -3_i32..=0 {
        for dz in -6_i32..=6 {
            for dx in -6_i32..=6 {
                set_world(chunk, origin, c.x + dx, c.y + dy, c.z + dz, BlockId::GRAVEL);
            }
        }
    }
    // Two pitched explorer tents.
    for &(tx, tz) in &[(-3_i32, -2_i32), (3_i32, 2_i32)] {
        for dy in 1_i32..=3 {
            let half = 3 - dy;
            for dz in -2_i32..=2 {
                for dx in -half..=half {
                    let b = if dx.abs() == half || dy == 3 {
                        BlockId::SNOW
                    } else {
                        BlockId::AIR
                    };
                    set_world(chunk, origin, c.x + tx + dx, c.y + dy, c.z + tz + dz, b);
                }
            }
        }
    }
    // Central glowing campfire & supply crates + trail beacon.
    set_world(chunk, origin, c.x, c.y + 1, c.z, BlockId::LAVA);
    for &(ox, oz) in &[(-1, 0), (1, 0), (0, -1), (0, 1)] {
        set_world(chunk, origin, c.x + ox, c.y + 1, c.z + oz, BlockId::STONE);
    }
    set_world(chunk, origin, c.x - 4, c.y + 1, c.z + 3, BlockId::PLANKS);
    set_world(chunk, origin, c.x + 4, c.y + 1, c.z - 3, BlockId::LANTERN);
    set_world(chunk, origin, c.x + 4, c.y + 2, c.z - 3, BlockId::BEACON_CORE);
}

#[inline]
fn region_hash(rx: i32, rz: i32, seed: u32) -> u64 {
    let mut h = (rx as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (rz as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= (seed as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::CHUNK_SIZE;

    #[test]
    fn landmarks_are_deterministic_and_stamp_across_chunks() {
        let sample = |_wx: i32, _wz: i32| (16, Biome::Plains);
        let l1 = landmark_for_region(IVec2::new(1, 0), 42, 12, sample)
            .expect("guaranteed region (1, 0) must spawn a landmark");
        let l2 = landmark_for_region(IVec2::new(1, 0), 42, 12, sample)
            .expect("landmark generation must be deterministic");
        assert_eq!(l1, l2);

        // Stamp into every chunk intersecting the landmark's vertical/horizontal extent.
        let base_cx = l1.position.x.div_euclid(CHUNK_SIZE_I32);
        let base_cy = l1.position.y.div_euclid(CHUNK_SIZE_I32);
        let base_cz = l1.position.z.div_euclid(CHUNK_SIZE_I32);

        let mut total_beacon = 0usize;
        let mut total_non_air = 0usize;

        for cy in (base_cy - 1)..=(base_cy + 2) {
            for cz in (base_cz - 1)..=(base_cz + 1) {
                for cx in (base_cx - 1)..=(base_cx + 1) {
                    let mut chunk = ChunkData::new_empty();
                    stamp_landmark_into_chunk(&l1, &mut chunk, IVec3::new(cx, cy, cz));
                    for y in 0..CHUNK_SIZE {
                        for z in 0..CHUNK_SIZE {
                            for x in 0..CHUNK_SIZE {
                                let b = chunk.get(x, y, z);
                                if b != BlockId::AIR {
                                    total_non_air += 1;
                                }
                                if b == BlockId::BEACON_CORE {
                                    total_beacon += 1;
                                }
                            }
                        }
                    }
                }
            }
        }

        assert!(total_non_air > 50, "expected substantial landmark geometry");
        assert!(total_beacon >= 1, "expected at least one BEACON_CORE block");
    }
}
