//! Wildlife species descriptors and biome habitat selection.

use crate::worldgen::Biome;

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

/// Selects a habitat-appropriate creature species for `biome` using a deterministic `roll`.
pub fn pick_creature_for_biome(biome: Biome, roll: u32) -> CreatureKind {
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
