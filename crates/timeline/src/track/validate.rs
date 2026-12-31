//! Tout ce que la piste viole, rapporté en entier : chaque paire de clips
//! ou de calques qui partagent un instant, chaque transition hors coupe ou
//! trop longue.
//!
//! `invariants` rend la première faute et sert de preuve ; ici, la piste
//! est un état lu sans ses règles ([`Track::unvalidated`]), et l'appelant
//! veut tout savoir avant de décider. Les règles sont les mêmes, lues sur
//! le même état : ce que `check_invariants` refuse est rapporté ici, sauf
//! ce que la lecture sans règles refuse encore — un clip sans intervalle,
//! une transition sans durée, un calque sur une piste d'une autre nature.

use std::cmp::max;

use crate::ids::ClipId;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::track::cut::longest_transition;
use crate::track::{Track, stored_range};
use crate::violation::{Violation, ViolationKind};

impl Track {
    /// Ajoute à `into` tout ce que la piste viole, dans cet ordre : chaque
    /// paire de clips qui se chevauchent ([`ViolationKind::Overlap`]),
    /// chaque transition posée hors d'une coupe
    /// ([`ViolationKind::TransitionWithoutCut`]) ou plus longue que le plus
    /// court de ses deux clips ([`ViolationKind::TransitionTooLong`]),
    /// chaque paire de calques qui se chevauchent
    /// ([`ViolationKind::LayerOverlap`]).
    pub(crate) fn violations(&self, into: &mut Vec<Violation>) {
        let clips = self
            .clips
            .values()
            .map(|clip| (clip.id, stored_range(clip)));
        for (a, b) in overlapping_pairs(clips) {
            into.push(self.violation(vec![a, b], ViolationKind::Overlap));
        }
        self.transition_violations(into);
        let layers = self.layers.values().map(|layer| (layer.id, layer.range));
        for (a, b) in overlapping_pairs(layers) {
            into.push(self.violation(Vec::new(), ViolationKind::LayerOverlap { a, b }));
        }
    }

    fn transition_violations(&self, into: &mut Vec<Violation>) {
        for (&at, transition) in &self.transitions {
            let Ok((outgoing, incoming)) = self.cut_at(at) else {
                let kind = ViolationKind::TransitionWithoutCut { at };
                into.push(self.violation(Vec::new(), kind));
                continue;
            };
            let max = longest_transition(outgoing, incoming);
            if max < transition.duration {
                let kind = ViolationKind::TransitionTooLong { at, max };
                into.push(self.violation(vec![outgoing.id, incoming.id], kind));
            }
        }
    }

    /// Une violation située sur cette piste.
    fn violation(&self, clips: Vec<ClipId>, kind: ViolationKind) -> Violation {
        Violation {
            track: Some(self.id),
            clips,
            kind,
        }
    }
}

/// Chaque paire d'éléments qui partagent un instant, `items` étant par
/// instant de début croissant : le premier de la paire commence le premier.
///
/// Un élément n'est comparé à ceux d'avant que s'il commence avant la fin
/// du plus tardif d'entre eux : sur une piste valide, le parcours est
/// linéaire, et seule une piste fautive paie ses comparaisons.
fn overlapping_pairs<T: Copy>(items: impl Iterator<Item = (T, TimeRange)>) -> Vec<(T, T)> {
    let mut pairs = Vec::new();
    let mut before: Vec<(T, TimeRange)> = Vec::new();
    let mut latest_end: Option<Timecode> = None;
    for (id, range) in items {
        if latest_end.is_some_and(|end| range.start() < end) {
            let overlapping = before
                .iter()
                .filter(|(_, placed)| placed.overlaps(&range))
                .map(|(placed, _)| (*placed, id));
            pairs.extend(overlapping);
        }
        latest_end = Some(latest_end.map_or(range.end(), |end| max(end, range.end())));
        before.push((id, range));
    }
    pairs
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::ids::IdGen;
    use crate::track::tests::{layer_at, seconds_at, text_track, tiled};
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    #[test]
    fn a_track_built_by_its_writes_violates_nothing() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 2), (3, 1)])?;
        track.set_transition(Timecode::new(1, 1)?, fade(1, 2)?)?;
        let mut found = Vec::new();
        track.violations(&mut found);
        assert_eq!(found, []);
        Ok(())
    }

    #[test]
    fn every_pair_of_overlapping_clips_is_reported_once_earliest_first() -> TestResult {
        let mut ids = IdGen::new();
        // `[0, 5)` couvre `[1, 2)` et `[3, 4)`, qui ne se touchent pas ;
        // `[3, 4)` et `[7/2, 6)` se chevauchent entre eux.
        let (mut track, clips) = tiled(&mut ids, &[(0, 5)])?;
        let mut late = seconds_at(&mut ids, 3, 5)?;
        late.position = Timecode::new(7, 2)?;
        let inside = [seconds_at(&mut ids, 1, 1)?, seconds_at(&mut ids, 3, 1)?];
        for clip in inside.iter().cloned().chain([late.clone()]) {
            track.clips.insert(clip.position, clip);
        }
        let mut found = Vec::new();
        track.violations(&mut found);
        let pairs: Vec<(Vec<ClipId>, ViolationKind)> = found
            .into_iter()
            .map(|violation| (violation.clips, violation.kind))
            .collect();
        let (long, a, b) = (clips[0].id, inside[0].id, inside[1].id);
        assert_eq!(
            pairs,
            [
                (vec![long, a], ViolationKind::Overlap),
                (vec![long, b], ViolationKind::Overlap),
                (vec![long, late.id], ViolationKind::Overlap),
                (vec![b, late.id], ViolationKind::Overlap),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_transition_off_a_cut_and_one_too_long_are_both_reported() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 2), (2, 1)])?;
        let cut = Timecode::new(2, 1)?;
        track.transitions.insert(cut, fade(3, 2)?);
        let nowhere = Timecode::new(1, 1)?;
        track.transitions.insert(nowhere, fade(1, 2)?);
        let mut found = Vec::new();
        track.violations(&mut found);
        assert_eq!(
            found,
            [
                Violation {
                    track: Some(track.id()),
                    clips: Vec::new(),
                    kind: ViolationKind::TransitionWithoutCut { at: nowhere },
                },
                Violation {
                    track: Some(track.id()),
                    clips: vec![clips[0].id, clips[1].id],
                    kind: ViolationKind::TransitionTooLong {
                        at: cut,
                        max: Timecode::new(1, 1)?,
                    },
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn overlapping_layers_are_reported_like_clips() -> TestResult {
        let mut ids = IdGen::new();
        let mut text = text_track(&mut ids)?;
        let first = layer_at(&mut ids, 0, 2)?;
        let second = layer_at(&mut ids, 1, 2)?;
        text.add_layer(first.clone())?;
        text.layers.insert(second.range.start(), second.clone());
        let mut found = Vec::new();
        text.violations(&mut found);
        assert_eq!(
            found,
            [Violation {
                track: Some(text.id()),
                clips: Vec::new(),
                kind: ViolationKind::LayerOverlap {
                    a: first.id,
                    b: second.id,
                },
            }]
        );
        Ok(())
    }
}
