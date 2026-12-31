//! Retirer un intervalle de toutes les pistes, trou refermé (SV-466) :
//! extraire entre les points d'entrée et de sortie (`'`, comme Premiere),
//! ou raccourcir jusqu'à la tête de lecture (Q et W).
//!
//! **Un seul `extract`**, celui de « Couper les silences » (`hush.rs`) :
//! chaque piste non verrouillée perd l'intervalle, et ce qui suit avance.
//! Une piste verrouillée ne bouge pas, comme le serveur le veut.
//!
//! **Sans garde** : l'intervalle est absolu, comme l'instant d'un
//! marqueur, et ne nomme aucun clip ; le serveur l'applique à ce qu'il
//! porte.

use svarog_timeline::{TimeRange, Timecode};

use super::{Edit, Op};
use crate::domain::scene::Scene;

/// Le côté de la tête de lecture que Q ou W raccourcit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
    /// De la coupe précédente à la tête de lecture (Q).
    Previous,
    /// De la tête de lecture à la coupe suivante (W).
    Next,
}

impl Edit {
    /// L'intervalle de `from` à `to` retiré de chaque piste non
    /// verrouillée, trou refermé ; `None` s'il est vide ou à l'envers.
    #[must_use]
    pub fn extract(from: Timecode, to: Timecode) -> Option<Self> {
        let length = to.checked_sub(from).ok()?;
        if length <= Timecode::ZERO {
            return None;
        }
        let range = TimeRange::new(from, length).ok()?;
        Some(Self {
            op: Op::Extract { range },
            guard: Vec::new(),
        })
    }

    /// Ce qui sépare la tête de lecture `playhead` de la coupe de `scene`
    /// vers `toward`, retiré ; `None` sans coupe de ce côté.
    #[must_use]
    pub fn trim_to(scene: &Scene, playhead: Timecode, toward: Toward) -> Option<Self> {
        match toward {
            Toward::Previous => Self::extract(scene.previous_cut(playhead)?, playhead),
            Toward::Next => Self::extract(playhead, scene.next_cut(playhead)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{TimeRange, Timecode};

    use super::Toward;
    use crate::domain::edit::{Edit, Op};
    use crate::domain::scene::tests::test_scene;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// L'intervalle que `edit` retire.
    fn extracted(edit: Option<Edit>) -> Option<TimeRange> {
        match edit?.op {
            Op::Extract { range } => Some(range),
            _ => None,
        }
    }

    #[test]
    fn an_empty_or_reversed_interval_extracts_nothing() -> TestResult {
        let one = Timecode::new(1, 1)?;
        assert_eq!(Edit::extract(one, one), None);
        assert_eq!(Edit::extract(one, Timecode::ZERO), None);
        Ok(())
    }

    /// Le projet de test : plans en [0, 3), [3, 6), [6, 9), voix en [1, 11).
    #[test]
    fn q_takes_from_the_previous_cut_to_the_playhead() -> TestResult {
        let scene = test_scene()?;
        let at = Timecode::new(15, 2)?;
        let edit = Edit::trim_to(&scene, at, Toward::Previous);
        let six = Timecode::new(6, 1)?;
        assert_eq!(
            extracted(edit),
            Some(TimeRange::new(six, at.checked_sub(six)?)?)
        );
        Ok(())
    }

    #[test]
    fn w_takes_from_the_playhead_to_the_next_cut() -> TestResult {
        let scene = test_scene()?;
        let at = Timecode::new(15, 2)?;
        let edit = Edit::trim_to(&scene, at, Toward::Next);
        let nine = Timecode::new(9, 1)?;
        assert_eq!(
            extracted(edit),
            Some(TimeRange::new(at, nine.checked_sub(at)?)?)
        );
        Ok(())
    }

    #[test]
    fn w_past_the_last_cut_takes_nothing() -> TestResult {
        let scene = test_scene()?;
        assert_eq!(
            Edit::trim_to(&scene, Timecode::new(11, 1)?, Toward::Next),
            None
        );
        Ok(())
    }
}
