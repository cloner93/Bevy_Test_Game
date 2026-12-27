//! Biome-aware articulated voxel wildlife with realistic gaits, grazing, fleeing, and flight.
//!
//! Spawns multi-part voxel creatures around the player (deer, rabbits, foxes, camels,
//! frogs, soaring birds, butterflies, fish, and sea turtles) with animated limbs,
//! head grazing, tail sway, smooth turning, and player-proximity fleeing behavior.

use bevy::prelude::*;

use crate::player::Player;
use crate::worldgen::{ActiveGenerator, Biome, WorldGenConfig};

const MAX_CREATURES: usize = 28;
const SPAWN_MIN_RADIUS: f32 = 16.0;
const SPAWN_MAX_RADIUS: f32 = 56.0;
const DESPAWN_RADIUS: f32 = 76.0;
const FLEE_TRIGGER_DIST: f32 = 7.5;
const FLEE_SAFE_DIST: f32 = 17.0;

/// Distinct real-world wildlife archetypes.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum CreatureKind {
    Deer,
    Rabbit,
    Fox,
    Camel,
    Frog,
    Bird,
    Butterfly,
    Fish,
    SeaTurtle,
}

impl CreatureKind {
    /// Whether this creature is timid and bolts away when the player gets too close.
    pub const fn is_timid(self) -> bool {
        matches!(
            self,
            CreatureKind::Deer | CreatureKind::Rabbit | CreatureKind::Fox | CreatureKind::Frog
        )
    }
}

/// High-level autonomous behavior state.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum AiState {
    IdleGrazing,
    Wandering,
    Fleeing,
}

#[derive(Component, Debug)]
pub struct Wildlife {
    kind: CreatureKind,
    state: AiState,
    heading: f32,
    target_heading: f32,
    base_speed: f32,
    state_timer: f32,
    phase: f32,
    altitude: f32,
    gait_cycle: f32,
}

impl Wildlife {
    /// Current autonomous AI state (used by Developer Mode debug overlays).
    #[inline]
    pub const fn ai_state(&self) -> AiState {
        self.state
    }

    /// Current horizontal yaw heading in radians.
    #[inline]
    pub const fn heading(&self) -> f32 {
        self.heading
    }
}

#[derive(Component)]
struct LegPart {
    /// `+1.0` for FL/BR pair, `-1.0` for FR/BL pair (natural diagonal trot gait).
    gait_sign: f32,
    base_y: f32,
}

#[derive(Component)]
struct HeadPart {
    base_pitch: f32,
}

#[derive(Component)]
struct TailPart;

#[derive(Component)]
struct WingLeft;

#[derive(Component)]
struct WingRight;

#[derive(Resource)]
struct WildlifeAssets {
    deer_body: Handle<StandardMaterial>,
    deer_belly: Handle<StandardMaterial>,
    antler: Handle<StandardMaterial>,
    dark_eye: Handle<StandardMaterial>,
    rabbit_fur: Handle<StandardMaterial>,
    pink_ear: Handle<StandardMaterial>,
    fox_fur: Handle<StandardMaterial>,
    white_tip: Handle<StandardMaterial>,
    camel_fur: Handle<StandardMaterial>,
    frog_skin: Handle<StandardMaterial>,
    bird_body: Handle<StandardMaterial>,
    bird_beak: Handle<StandardMaterial>,
    butterfly_wing: Handle<StandardMaterial>,
    fish_body: Handle<StandardMaterial>,
    turtle_shell: Handle<StandardMaterial>,
    unit_cube: Handle<Mesh>,
}

#[derive(Resource, Default)]
struct WildlifeSpawnTimer {
    cooldown: f32,
    nonce: u32,
}

fn setup_wildlife_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut mat = |r: f32, g: f32, b: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 0.88,
            ..default()
        })
    };
    commands.insert_resource(WildlifeAssets {
        deer_body: mat(0.56, 0.36, 0.21),
        deer_belly: mat(0.76, 0.64, 0.48),
        antler: mat(0.84, 0.78, 0.64),
        dark_eye: mat(0.08, 0.08, 0.10),
        rabbit_fur: mat(0.86, 0.84, 0.80),
        pink_ear: mat(0.92, 0.68, 0.70),
        fox_fur: mat(0.86, 0.40, 0.15),
        white_tip: mat(0.95, 0.94, 0.92),
        camel_fur: mat(0.82, 0.68, 0.44),
        frog_skin: mat(0.24, 0.62, 0.25),
        bird_body: mat(0.26, 0.31, 0.40),
        bird_beak: mat(0.95, 0.76, 0.20),
        butterfly_wing: mat(0.98, 0.72, 0.18),
        fish_body: mat(0.94, 0.50, 0.18),
        turtle_shell: mat(0.22, 0.50, 0.32),
        unit_cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
    });
}

fn pick_creature_for_biome(biome: Biome, roll: u32) -> CreatureKind {
    match biome {
        Biome::Plains => match roll % 5 {
            0 => CreatureKind::Deer,
            1 => CreatureKind::Rabbit,
            2 => CreatureKind::Butterfly,
            3 => CreatureKind::Bird,
            _ => CreatureKind::Deer,
        },
        Biome::Forest => match roll % 5 {
            0 => CreatureKind::Deer,
            1 => CreatureKind::Fox,
            2 => CreatureKind::Rabbit,
            3 => CreatureKind::Bird,
            _ => CreatureKind::Butterfly,
        },
        Biome::Desert => match roll % 3 {
            0 | 1 => CreatureKind::Camel,
            _ => CreatureKind::Bird,
        },
        Biome::SnowyPeaks => match roll % 3 {
            0 => CreatureKind::Fox,
            1 => CreatureKind::Rabbit,
            _ => CreatureKind::Bird,
        },
        Biome::Swamp => match roll % 3 {
            0 | 1 => CreatureKind::Frog,
            _ => CreatureKind::Bird,
        },
        Biome::Ocean => match roll % 4 {
            0 | 1 => CreatureKind::Fish,
            2 => CreatureKind::SeaTurtle,
            _ => CreatureKind::Bird,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_and_recycle_wildlife(
    mut commands: Commands,
    time: Res<Time>,
    gen_config: Res<WorldGenConfig>,
    terrain_gen: Res<ActiveGenerator>,
    assets: Res<WildlifeAssets>,
    mut timer: ResMut<WildlifeSpawnTimer>,
    player_q: Query<&Transform, With<Player>>,
    creatures_q: Query<(Entity, &Transform), With<Wildlife>>,
) {
    let Ok(player_tf) = player_q.single() else {
        return;
    };
    let player_xz = Vec2::new(player_tf.translation.x, player_tf.translation.z);

    let mut alive = 0usize;
    for (entity, tf) in &creatures_q {
        let pos_xz = Vec2::new(tf.translation.x, tf.translation.z);
        if pos_xz.distance(player_xz) > DESPAWN_RADIUS {
            commands.entity(entity).despawn();
        } else {
            alive += 1;
        }
    }

    if alive >= MAX_CREATURES {
        return;
    }

    timer.cooldown -= time.delta_secs();
    if timer.cooldown > 0.0 {
        return;
    }
    timer.cooldown = 0.30;
    timer.nonce = timer.nonce.wrapping_add(1);

    let h1 = hash_u32(timer.nonce * 37 + 11);
    let h2 = hash_u32(timer.nonce * 59 + 23);
    let angle = (h1 as f32 / u32::MAX as f32) * std::f32::consts::TAU;
    let dist =
        SPAWN_MIN_RADIUS + (h2 as f32 / u32::MAX as f32) * (SPAWN_MAX_RADIUS - SPAWN_MIN_RADIUS);
    let wx = player_xz.x + angle.cos() * dist;
    let wz = player_xz.y + angle.sin() * dist;

    let surface = terrain_gen.0.surface_height(wx.floor() as i32, wz.floor() as i32);
    let biome = terrain_gen.0.biome_at(wx.floor() as i32, wz.floor() as i32);
    let kind = pick_creature_for_biome(biome, h1 ^ h2);

    let (spawn_y, altitude) = match kind {
        CreatureKind::Fish | CreatureKind::SeaTurtle => {
            if surface >= gen_config.sea_level - 1 {
                return;
            }
            let water_y = (gen_config.sea_level as f32 - 1.2).max(surface as f32 + 0.8);
            (water_y, water_y)
        }
        CreatureKind::Bird => {
            let sky_y = surface.max(gen_config.sea_level) as f32 + 12.0 + (h1 % 10) as f32;
            (sky_y, sky_y)
        }
        CreatureKind::Butterfly => {
            if surface <= gen_config.sea_level {
                return;
            }
            (surface as f32 + 2.0, 1.4)
        }
        _ => {
            if surface <= gen_config.sea_level {
                return;
            }
            (surface as f32 + 1.0, 0.0)
        }
    };

    let base_speed = match kind {
        CreatureKind::Deer => 2.1,
        CreatureKind::Rabbit => 2.4,
        CreatureKind::Fox => 2.7,
        CreatureKind::Camel => 1.5,
        CreatureKind::Frog => 1.4,
        CreatureKind::Bird => 6.0,
        CreatureKind::Butterfly => 1.8,
        CreatureKind::Fish => 2.5,
        CreatureKind::SeaTurtle => 1.2,
    };

    let heading = (h2 as f32 / u32::MAX as f32) * std::f32::consts::TAU;
    let root = commands
        .spawn((
            Wildlife {
                kind,
                state: AiState::Wandering,
                heading,
                target_heading: heading,
                base_speed,
                state_timer: 2.5 + (h1 % 5) as f32,
                phase: (h2 % 100) as f32 * 0.1,
                altitude,
                gait_cycle: 0.0,
            },
            Transform::from_xyz(wx, spawn_y, wz).with_rotation(Quat::from_rotation_y(heading)),
            Visibility::default(),
        ))
        .id();

    build_creature_parts(&mut commands, root, kind, &assets);
}

fn build_creature_parts(
    commands: &mut Commands,
    root: Entity,
    kind: CreatureKind,
    assets: &WildlifeAssets,
) {
    let cube = assets.unit_cube.clone();
    commands.entity(root).with_children(|p| {
        let mut part = |pos: Vec3, scale: Vec3, mat: Handle<StandardMaterial>| {
            p.spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(pos).with_scale(scale),
            ));
        };

        match kind {
            CreatureKind::Deer => {
                // Slender body + lighter belly.
                part(Vec3::new(0.0, 0.78, 0.0), Vec3::new(0.42, 0.36, 0.96), assets.deer_body.clone());
                part(Vec3::new(0.0, 0.62, 0.0), Vec3::new(0.36, 0.12, 0.86), assets.deer_belly.clone());
                // Articulated neck + head + snout + eyes + branched antlers.
                p.spawn((
                    HeadPart { base_pitch: 0.0 },
                    Transform::from_xyz(0.0, 0.96, -0.40),
                    Visibility::default(),
                ))
                .with_children(|h| {
                    let mut hp = |pos: Vec3, scale: Vec3, mat: Handle<StandardMaterial>| {
                        h.spawn((
                            Mesh3d(cube.clone()),
                            MeshMaterial3d(mat),
                            Transform::from_translation(pos).with_scale(scale),
                        ));
                    };
                    hp(Vec3::new(0.0, 0.18, -0.04), Vec3::new(0.20, 0.42, 0.22), assets.deer_body.clone());
                    hp(Vec3::new(0.0, 0.42, -0.14), Vec3::new(0.24, 0.22, 0.34), assets.deer_body.clone());
                    hp(Vec3::new(0.0, 0.37, -0.34), Vec3::new(0.14, 0.12, 0.14), assets.dark_eye.clone());
                    hp(Vec3::new(-0.12, 0.45, -0.22), Vec3::new(0.04, 0.06, 0.06), assets.dark_eye.clone());
                    hp(Vec3::new(0.12, 0.45, -0.22), Vec3::new(0.04, 0.06, 0.06), assets.dark_eye.clone());
                    hp(Vec3::new(-0.12, 0.64, -0.10), Vec3::new(0.06, 0.30, 0.06), assets.antler.clone());
                    hp(Vec3::new(0.12, 0.64, -0.10), Vec3::new(0.06, 0.30, 0.06), assets.antler.clone());
                    hp(Vec3::new(-0.20, 0.74, -0.14), Vec3::new(0.14, 0.05, 0.05), assets.antler.clone());
                    hp(Vec3::new(0.20, 0.74, -0.14), Vec3::new(0.14, 0.05, 0.05), assets.antler.clone());
                });
                // Short white-tipped tail.
                p.spawn((
                    TailPart,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.white_tip.clone()),
                    Transform::from_xyz(0.0, 0.86, 0.52).with_scale(Vec3::new(0.12, 0.14, 0.18)),
                ));
                // 4 articulated legs with diagonal gait signs.
                for &(lx, lz, sign) in &[
                    (-0.14, -0.34, 1.0),
                    (0.14, -0.34, -1.0),
                    (-0.14, 0.34, -1.0),
                    (0.14, 0.34, 1.0),
                ] {
                    p.spawn((
                        LegPart { gait_sign: sign, base_y: 0.32 },
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(assets.deer_body.clone()),
                        Transform::from_xyz(lx, 0.32, lz).with_scale(Vec3::new(0.10, 0.64, 0.10)),
                    ));
                }
            }
            CreatureKind::Rabbit => {
                part(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.28, 0.24, 0.40), assets.rabbit_fur.clone());
                p.spawn((
                    HeadPart { base_pitch: 0.0 },
                    Transform::from_xyz(0.0, 0.34, -0.20),
                    Visibility::default(),
                ))
                .with_children(|h| {
                    let mut hp = |pos: Vec3, scale: Vec3, mat: Handle<StandardMaterial>| {
                        h.spawn((
                            Mesh3d(cube.clone()),
                            MeshMaterial3d(mat),
                            Transform::from_translation(pos).with_scale(scale),
                        ));
                    };
                    hp(Vec3::ZERO, Vec3::new(0.22, 0.20, 0.24), assets.rabbit_fur.clone());
                    hp(Vec3::new(-0.09, 0.02, -0.08), Vec3::new(0.05, 0.05, 0.05), assets.dark_eye.clone());
                    hp(Vec3::new(0.09, 0.02, -0.08), Vec3::new(0.05, 0.05, 0.05), assets.dark_eye.clone());
                    hp(Vec3::new(0.0, -0.02, -0.13), Vec3::new(0.06, 0.05, 0.04), assets.pink_ear.clone());
                    hp(Vec3::new(-0.06, 0.20, 0.02), Vec3::new(0.06, 0.24, 0.06), assets.rabbit_fur.clone());
                    hp(Vec3::new(0.06, 0.20, 0.02), Vec3::new(0.06, 0.24, 0.06), assets.rabbit_fur.clone());
                });
                p.spawn((
                    TailPart,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.white_tip.clone()),
                    Transform::from_xyz(0.0, 0.22, 0.24).with_scale(Vec3::splat(0.11)),
                ));
            }
            CreatureKind::Fox => {
                part(Vec3::new(0.0, 0.38, 0.0), Vec3::new(0.32, 0.26, 0.68), assets.fox_fur.clone());
                p.spawn((
                    HeadPart { base_pitch: 0.0 },
                    Transform::from_xyz(0.0, 0.44, -0.38),
                    Visibility::default(),
                ))
                .with_children(|h| {
                    let mut hp = |pos: Vec3, scale: Vec3, mat: Handle<StandardMaterial>| {
                        h.spawn((
                            Mesh3d(cube.clone()),
                            MeshMaterial3d(mat),
                            Transform::from_translation(pos).with_scale(scale),
                        ));
                    };
                    hp(Vec3::ZERO, Vec3::new(0.26, 0.22, 0.28), assets.fox_fur.clone());
                    hp(Vec3::new(0.0, -0.04, -0.19), Vec3::new(0.14, 0.10, 0.14), assets.white_tip.clone());
                    hp(Vec3::new(0.0, -0.03, -0.26), Vec3::new(0.06, 0.05, 0.04), assets.dark_eye.clone());
                    hp(Vec3::new(-0.11, 0.03, -0.11), Vec3::new(0.05, 0.05, 0.05), assets.dark_eye.clone());
                    hp(Vec3::new(0.11, 0.03, -0.11), Vec3::new(0.05, 0.05, 0.05), assets.dark_eye.clone());
                    hp(Vec3::new(-0.09, 0.15, 0.02), Vec3::new(0.08, 0.12, 0.06), assets.dark_eye.clone());
                    hp(Vec3::new(0.09, 0.15, 0.02), Vec3::new(0.08, 0.12, 0.06), assets.dark_eye.clone());
                });
                p.spawn((
                    TailPart,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.white_tip.clone()),
                    Transform::from_xyz(0.0, 0.38, 0.50).with_scale(Vec3::new(0.16, 0.16, 0.44)),
                ));
                for &(lx, lz, sign) in &[
                    (-0.11, -0.22, 1.0),
                    (0.11, -0.22, -1.0),
                    (-0.11, 0.22, -1.0),
                    (0.11, 0.22, 1.0),
                ] {
                    p.spawn((
                        LegPart { gait_sign: sign, base_y: 0.15 },
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(assets.dark_eye.clone()),
                        Transform::from_xyz(lx, 0.15, lz).with_scale(Vec3::new(0.08, 0.30, 0.08)),
                    ));
                }
            }
            CreatureKind::Camel => {
                part(Vec3::new(0.0, 1.05, 0.0), Vec3::new(0.62, 0.54, 1.24), assets.camel_fur.clone());
                part(Vec3::new(0.0, 1.42, 0.05), Vec3::new(0.46, 0.30, 0.52), assets.camel_fur.clone());
                p.spawn((
                    HeadPart { base_pitch: 0.0 },
                    Transform::from_xyz(0.0, 1.15, -0.64),
                    Visibility::default(),
                ))
                .with_children(|h| {
                    let mut hp = |pos: Vec3, scale: Vec3, mat: Handle<StandardMaterial>| {
                        h.spawn((
                            Mesh3d(cube.clone()),
                            MeshMaterial3d(mat),
                            Transform::from_translation(pos).with_scale(scale),
                        ));
                    };
                    hp(Vec3::new(0.0, 0.28, -0.06), Vec3::new(0.26, 0.64, 0.26), assets.camel_fur.clone());
                    hp(Vec3::new(0.0, 0.58, -0.22), Vec3::new(0.30, 0.26, 0.44), assets.camel_fur.clone());
                    hp(Vec3::new(-0.14, 0.62, -0.32), Vec3::new(0.05, 0.06, 0.06), assets.dark_eye.clone());
                    hp(Vec3::new(0.14, 0.62, -0.32), Vec3::new(0.05, 0.06, 0.06), assets.dark_eye.clone());
                });
                p.spawn((
                    TailPart,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.deer_body.clone()),
                    Transform::from_xyz(0.0, 0.96, 0.66).with_scale(Vec3::new(0.08, 0.34, 0.08)),
                ));
                for &(lx, lz, sign) in &[
                    (-0.22, -0.44, 1.0),
                    (0.22, -0.44, -1.0),
                    (-0.22, 0.44, -1.0),
                    (0.22, 0.44, 1.0),
                ] {
                    p.spawn((
                        LegPart { gait_sign: sign, base_y: 0.44 },
                        Mesh3d(cube.clone()),
                        MeshMaterial3d(assets.camel_fur.clone()),
                        Transform::from_xyz(lx, 0.44, lz).with_scale(Vec3::new(0.14, 0.88, 0.14)),
                    ));
                }
            }
            CreatureKind::Frog => {
                part(Vec3::new(0.0, 0.14, 0.0), Vec3::new(0.30, 0.18, 0.34), assets.frog_skin.clone());
                part(Vec3::new(-0.09, 0.25, -0.10), Vec3::new(0.09, 0.09, 0.09), assets.white_tip.clone());
                part(Vec3::new(0.09, 0.25, -0.10), Vec3::new(0.09, 0.09, 0.09), assets.white_tip.clone());
                part(Vec3::new(-0.09, 0.26, -0.14), Vec3::new(0.04, 0.04, 0.04), assets.dark_eye.clone());
                part(Vec3::new(0.09, 0.26, -0.14), Vec3::new(0.04, 0.04, 0.04), assets.dark_eye.clone());
            }
            CreatureKind::Bird => {
                part(Vec3::ZERO, Vec3::new(0.24, 0.18, 0.56), assets.bird_body.clone());
                part(Vec3::new(0.0, 0.04, -0.34), Vec3::new(0.18, 0.16, 0.18), assets.white_tip.clone());
                part(Vec3::new(0.0, 0.02, -0.48), Vec3::new(0.08, 0.06, 0.14), assets.bird_beak.clone());
                p.spawn((
                    WingLeft,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.bird_body.clone()),
                    Transform::from_xyz(-0.40, 0.04, 0.0).with_scale(Vec3::new(0.64, 0.05, 0.26)),
                ));
                p.spawn((
                    WingRight,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.bird_body.clone()),
                    Transform::from_xyz(0.40, 0.04, 0.0).with_scale(Vec3::new(0.64, 0.05, 0.26)),
                ));
            }
            CreatureKind::Butterfly => {
                part(Vec3::ZERO, Vec3::new(0.05, 0.05, 0.20), assets.dark_eye.clone());
                p.spawn((
                    WingLeft,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.butterfly_wing.clone()),
                    Transform::from_xyz(-0.14, 0.0, 0.0).with_scale(Vec3::new(0.24, 0.02, 0.24)),
                ));
                p.spawn((
                    WingRight,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.butterfly_wing.clone()),
                    Transform::from_xyz(0.14, 0.0, 0.0).with_scale(Vec3::new(0.24, 0.02, 0.24)),
                ));
            }
            CreatureKind::Fish => {
                part(Vec3::ZERO, Vec3::new(0.14, 0.22, 0.44), assets.fish_body.clone());
                part(Vec3::new(-0.07, 0.04, -0.14), Vec3::new(0.04, 0.04, 0.04), assets.dark_eye.clone());
                part(Vec3::new(0.07, 0.04, -0.14), Vec3::new(0.04, 0.04, 0.04), assets.dark_eye.clone());
                p.spawn((
                    TailPart,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.white_tip.clone()),
                    Transform::from_xyz(0.0, 0.0, 0.29).with_scale(Vec3::new(0.06, 0.22, 0.16)),
                ));
            }
            CreatureKind::SeaTurtle => {
                part(Vec3::ZERO, Vec3::new(0.74, 0.26, 0.88), assets.turtle_shell.clone());
                part(Vec3::new(0.0, -0.02, -0.56), Vec3::new(0.24, 0.18, 0.28), assets.frog_skin.clone());
                p.spawn((
                    WingLeft,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.frog_skin.clone()),
                    Transform::from_xyz(-0.52, -0.04, -0.16).with_scale(Vec3::new(0.38, 0.07, 0.22)),
                ));
                p.spawn((
                    WingRight,
                    Mesh3d(cube.clone()),
                    MeshMaterial3d(assets.frog_skin.clone()),
                    Transform::from_xyz(0.52, -0.04, -0.16).with_scale(Vec3::new(0.38, 0.07, 0.22)),
                ));
            }
        }
    });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_wildlife_movement(
    time: Res<Time>,
    gen_config: Res<WorldGenConfig>,
    terrain_gen: Res<ActiveGenerator>,
    player_q: Query<&Transform, With<Player>>,
    mut creature_q: Query<(&mut Wildlife, &mut Transform, &Children), Without<Player>>,
    mut leg_q: Query<
        (&LegPart, &mut Transform),
        (
            Without<Wildlife>,
            Without<Player>,
            Without<HeadPart>,
            Without<TailPart>,
            Without<WingLeft>,
            Without<WingRight>,
        ),
    >,
    mut head_q: Query<
        (&HeadPart, &mut Transform),
        (
            Without<Wildlife>,
            Without<Player>,
            Without<LegPart>,
            Without<TailPart>,
            Without<WingLeft>,
            Without<WingRight>,
        ),
    >,
    mut tail_q: Query<
        &mut Transform,
        (
            With<TailPart>,
            Without<Wildlife>,
            Without<Player>,
            Without<LegPart>,
            Without<HeadPart>,
            Without<WingLeft>,
            Without<WingRight>,
        ),
    >,
    mut wing_l_q: Query<
        &mut Transform,
        (
            With<WingLeft>,
            Without<Wildlife>,
            Without<Player>,
            Without<LegPart>,
            Without<HeadPart>,
            Without<TailPart>,
            Without<WingRight>,
        ),
    >,
    mut wing_r_q: Query<
        &mut Transform,
        (
            With<WingRight>,
            Without<Wildlife>,
            Without<Player>,
            Without<LegPart>,
            Without<HeadPart>,
            Without<TailPart>,
            Without<WingLeft>,
        ),
    >,
) {
    let dt = time.delta_secs().min(0.05);
    let t = time.elapsed_secs();
    let player_xz = player_q
        .single()
        .map(|tf| Vec2::new(tf.translation.x, tf.translation.z))
        .unwrap_or(Vec2::ZERO);

    for (mut w, mut tf, children) in &mut creature_q {
        let pos_xz = Vec2::new(tf.translation.x, tf.translation.z);
        let dist_to_player = pos_xz.distance(player_xz);

        // Autonomous state transitions: timid land creatures flee if the player approaches.
        let is_land = !matches!(
            w.kind,
            CreatureKind::Bird | CreatureKind::Butterfly | CreatureKind::Fish | CreatureKind::SeaTurtle
        );
        if is_land && w.kind.is_timid() && dist_to_player < FLEE_TRIGGER_DIST {
            w.state = AiState::Fleeing;
            let away = (pos_xz - player_xz).normalize_or(Vec2::X);
            w.target_heading = (-away.x).atan2(-away.y);
            w.state_timer = 2.8;
        } else if w.state == AiState::Fleeing && dist_to_player > FLEE_SAFE_DIST {
            w.state = AiState::Wandering;
            w.state_timer = 3.0;
        } else {
            w.state_timer -= dt;
            if w.state_timer <= 0.0 {
                if is_land && w.state == AiState::Wandering && ((t * 5.1 + w.phase).sin() > 0.2) {
                    w.state = AiState::IdleGrazing;
                    w.state_timer = 2.2 + (t * 2.7 + w.phase).cos().abs() * 3.2;
                } else {
                    w.state = AiState::Wandering;
                    w.target_heading += (t * 7.3 + w.phase).sin() * 1.4;
                    w.state_timer = 2.5 + (t * 3.1 + w.phase).cos().abs() * 3.5;
                }
            }
        }

        // Smooth angular turn interpolation.
        let diff = wrap_angle(w.target_heading - w.heading);
        let turn_rate = if w.state == AiState::Fleeing { 7.0 } else { 3.2 };
        w.heading += diff.clamp(-turn_rate * dt, turn_rate * dt);

        let speed = match w.state {
            AiState::IdleGrazing => 0.0,
            AiState::Wandering => w.base_speed,
            AiState::Fleeing => w.base_speed * 2.05,
        };
        if speed > 0.05 {
            w.gait_cycle += dt * speed * 3.4;
        }

        let dir = Vec3::new(-w.heading.sin(), 0.0, -w.heading.cos());
        let next_xz = tf.translation + dir * speed * dt;
        let ground = terrain_gen
            .0
            .surface_height(next_xz.x.floor() as i32, next_xz.z.floor() as i32);

        let mut bank_roll = 0.0_f32;
        match w.kind {
            CreatureKind::Bird => {
                w.target_heading += 0.28 * dt;
                bank_roll = -0.22;
                tf.translation.x = next_xz.x;
                tf.translation.z = next_xz.z;
                let min_sky = ground.max(gen_config.sea_level) as f32 + 10.0;
                tf.translation.y = w.altitude.max(min_sky) + (t * 1.5 + w.phase).sin() * 1.4;
            }
            CreatureKind::Butterfly => {
                tf.translation.x = next_xz.x;
                tf.translation.z = next_xz.z;
                tf.translation.y =
                    ground.max(gen_config.sea_level) as f32 + 1.8 + (t * 4.4 + w.phase).sin() * 0.65;
            }
            CreatureKind::Fish | CreatureKind::SeaTurtle => {
                if ground < gen_config.sea_level - 1 {
                    tf.translation.x = next_xz.x;
                    tf.translation.z = next_xz.z;
                    tf.translation.y = (gen_config.sea_level as f32 - 1.2)
                        .max(ground as f32 + 0.8)
                        + (t * 2.0 + w.phase).sin() * 0.25;
                } else {
                    w.target_heading += std::f32::consts::PI * 0.75;
                }
            }
            _ => {
                if ground > gen_config.sea_level {
                    tf.translation.x = next_xz.x;
                    tf.translation.z = next_xz.z;
                    let hop = if speed > 0.05 {
                        match w.kind {
                            CreatureKind::Rabbit | CreatureKind::Frog => {
                                (w.gait_cycle.sin().max(0.0)).powi(2) * 0.58
                            }
                            _ => w.gait_cycle.sin().abs() * 0.06,
                        }
                    } else {
                        0.0
                    };
                    tf.translation.y = ground as f32 + 1.0 + hop;
                } else {
                    w.target_heading += std::f32::consts::PI * 0.85;
                }
            }
        }

        tf.rotation = Quat::from_rotation_y(w.heading) * Quat::from_rotation_z(bank_roll);

        // Animate articulated child limbs, head grazing, tail sway, and wings/flippers.
        let limb_swing = if speed > 0.05 {
            w.gait_cycle.sin() * if w.state == AiState::Fleeing { 0.65 } else { 0.42 }
        } else {
            0.0
        };
        let graze_pitch = if w.state == AiState::IdleGrazing {
            -0.48 + (t * 2.6 + w.phase).sin() * 0.10
        } else {
            (t * 1.4 + w.phase).sin() * 0.05
        };
        let tail_sway = (t * (if w.kind == CreatureKind::Fish { 11.0 } else { 4.2 }) + w.phase).sin()
            * if w.kind == CreatureKind::Fish { 0.42 } else { 0.22 };
        let wing_speed = match w.kind {
            CreatureKind::Butterfly => 16.0,
            CreatureKind::SeaTurtle => 3.5,
            _ => 7.0,
        };
        let wing_flap = (t * wing_speed + w.phase).sin() * 0.56;

        for child in children.iter() {
            if let Ok((leg, mut ltf)) = leg_q.get_mut(child) {
                ltf.rotation = Quat::from_rotation_x(limb_swing * leg.gait_sign);
                ltf.translation.y = leg.base_y + (limb_swing * leg.gait_sign).abs() * 0.04;
            } else if let Ok((head, mut htf)) = head_q.get_mut(child) {
                htf.rotation = Quat::from_rotation_x(head.base_pitch + graze_pitch);
            } else if let Ok(mut ttf) = tail_q.get_mut(child) {
                ttf.rotation = Quat::from_rotation_y(tail_sway);
            } else if let Ok(mut wl) = wing_l_q.get_mut(child) {
                wl.rotation = Quat::from_rotation_z(wing_flap);
            } else if let Ok(mut wr) = wing_r_q.get_mut(child) {
                wr.rotation = Quat::from_rotation_z(-wing_flap);
            }
        }
    }
}

#[inline]
fn wrap_angle(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

/// Plugin spawning and animating biome-aware articulated voxel wildlife.
pub struct WildlifePlugin;

impl Plugin for WildlifePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WildlifeSpawnTimer>()
            .add_systems(Startup, setup_wildlife_assets)
            .add_systems(
                Update,
                (spawn_and_recycle_wildlife, update_wildlife_movement).chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_wildlife_matches_expected_habitats() {
        assert_eq!(pick_creature_for_biome(Biome::Desert, 0), CreatureKind::Camel);
        assert_eq!(pick_creature_for_biome(Biome::Swamp, 0), CreatureKind::Frog);
        assert_eq!(pick_creature_for_biome(Biome::Ocean, 0), CreatureKind::Fish);
        assert_eq!(pick_creature_for_biome(Biome::Ocean, 2), CreatureKind::SeaTurtle);
        assert!(CreatureKind::Deer.is_timid());
        assert!(!CreatureKind::Camel.is_timid());
    }
}
