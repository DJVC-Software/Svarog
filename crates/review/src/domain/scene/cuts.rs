//! Les coupes de la scène, où flèche haut et flèche bas mènent la tête de
//! lecture (SV-398) : chaque borne d'un clip ou d'un calque, toutes pistes
//! confondues, comme les points de montage de Premiere ou de Resolve.
//!
//! **Toutes les pistes, verrouillées comprises.** Aller à une coupe n'écrit
//! rien : une piste verrouillée se regarde comme une autre.
//!
//! **Les marqueurs aussi** (SV-466) : Maj+Haut et Maj+Bas y mènent,
//! comme dans Resolve. La scène les garde triés par instant.
//!
//! **Un parcours de toute la scène par touche.** Une touche ne se presse
//! pas soixante fois par seconde, et l'élagage des rangées
//! (`Row::within`) demanderait une fenêtre que la coupe suivante n'a pas.

use svarog_timeline::Timecode;

use super::Scene;

impl Scene {
    /// La première coupe après `after`, strictement ; `None` après la
    /// dernière.
    #[must_use]
    pub fn next_cut(&self, after: Timecode) -> Option<Timecode> {
        self.cuts().filter(|at| *at > after).min()
    }

    /// La dernière coupe avant `before`, strictement ; `None` avant la
    /// première.
    #[must_use]
    pub fn previous_cut(&self, before: Timecode) -> Option<Timecode> {
        self.cuts().filter(|at| *at < before).max()
    }

    /// Le premier marqueur après `after`, strictement (Maj+Bas, SV-466) ;
    /// `None` après le dernier.
    #[must_use]
    pub fn next_marker(&self, after: Timecode) -> Option<Timecode> {
        self.markers.iter().map(|pin| pin.at).find(|at| *at > after)
    }

    /// Le dernier marqueur avant `before`, strictement (Maj+Haut) ;
    /// `None` avant le premier.
    #[must_use]
    pub fn previous_marker(&self, before: Timecode) -> Option<Timecode> {
        self.markers
            .iter()
            .rev()
            .map(|pin| pin.at)
            .find(|at| *at < before)
    }

    /// Chaque borne de chaque clip et de chaque calque, dans le désordre.
    fn cuts(&self) -> impl Iterator<Item = Timecode> + '_ {
        let blocks = self
            .lanes
            .iter()
            .flat_map(|lane| lane.clips.items().iter().chain(lane.layers.items()));
        blocks.flat_map(|block| [block.span.start(), block.span.end()])
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::Timecode;

    use crate::domain::scene::tests::{rich_scene, test_scene};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn seconds(at: i64) -> Result<Timecode, svarog_timeline::Error> {
        Timecode::new(at, 1)
    }

    /// Le projet de test : plans en [0, 3), [3, 6), [6, 9), voix en [1, 11).
    #[test]
    fn the_next_cut_is_the_nearest_bound_after_the_playhead_on_any_track() -> TestResult {
        let scene = test_scene()?;
        assert_eq!(scene.next_cut(Timecode::ZERO), Some(seconds(1)?));
        assert_eq!(scene.next_cut(seconds(3)?), Some(seconds(6)?));
        assert_eq!(scene.next_cut(seconds(11)?), None);
        Ok(())
    }

    #[test]
    fn the_previous_cut_is_the_nearest_bound_before_the_playhead() -> TestResult {
        let scene = test_scene()?;
        assert_eq!(scene.previous_cut(Timecode::new(15, 2)?), Some(seconds(6)?));
        assert_eq!(scene.previous_cut(seconds(1)?), Some(Timecode::ZERO));
        assert_eq!(scene.previous_cut(Timecode::ZERO), None);
        Ok(())
    }

    /// Le marqueur « revue » de la scène riche est en 3/2.
    #[test]
    fn shift_arrows_reach_the_markers_on_either_side() -> TestResult {
        let scene = rich_scene()?;
        let revue = Timecode::new(3, 2)?;
        assert_eq!(scene.next_marker(Timecode::ZERO), Some(revue));
        assert_eq!(scene.next_marker(revue), None);
        assert_eq!(scene.previous_marker(seconds(2)?), Some(revue));
        assert_eq!(scene.previous_marker(revue), None);
        Ok(())
    }
}
