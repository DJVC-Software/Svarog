//! La preuve sur l'état entier de ce que chaque écriture garde pas à pas.
//!
//! Les opérations l'appellent en `debug_assert` ; en release, les invariants
//! reposent sur elles seules. Elle sert aussi à juger un état écrit hors des
//! opérations, comme un fichier chargé (SV-042).

use crate::clip::Clip;
use crate::error::Error;
use crate::range::TimeRange;
use crate::track::Track;

impl Track {
    /// Deux clips consécutifs ne partagent aucun instant, chaque transition
    /// est posée sur une coupe avec une durée qui tient dans les deux clips,
    /// et les calques, disjoints, ne sont que sur une piste `Text`.
    ///
    /// # Errors
    ///
    /// [`Error::Overlap`] nommant les deux premiers clips qui se chevauchent,
    /// par instant de début croissant ; [`Error::ZeroSpeed`] ou
    /// [`Error::Overflow`] si un clip posé n'a plus d'intervalle sur la
    /// piste ; puis, pour la première transition fautive par instant
    /// croissant, [`Error::NoCutAt`], [`Error::EmptyRange`] ou
    /// [`Error::TransitionTooLong`] ; puis [`Error::WrongTrackKind`] si une
    /// piste d'une autre nature porte un calque, ou
    /// [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap)
    /// nommant les deux premiers calques qui se chevauchent.
    pub fn check_invariants(&self) -> Result<(), Error> {
        // Les clips d'abord : la règle d'une transition lit l'intervalle des
        // clips de sa coupe, qui doit tenir dans le type avant d'être lu.
        self.check_clips_disjoint()?;
        self.transitions
            .iter()
            .try_for_each(|(at, transition)| self.check_transition(*at, transition))?;
        self.check_layers()
    }

    fn check_clips_disjoint(&self) -> Result<(), Error> {
        let mut previous: Option<(&Clip, TimeRange)> = None;
        for clip in self.clips.values() {
            let range = clip.timeline_range()?;
            if let Some((placed, placed_range)) = previous
                && placed_range.overlaps(&range)
            {
                return Err(Error::Overlap {
                    track: self.id,
                    a: placed.id,
                    b: clip.id,
                });
            }
            previous = Some((clip, range));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::test_runner::TestCaseError;

    use crate::error::LayerError;
    use crate::ids::IdGen;
    use crate::timecode::Timecode;
    use crate::track::TrackKind;
    use crate::track::tests::{layer_at, second_at, seconds_at, text_track, tiled, track};
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn check_invariants_detects_an_overlap_written_behind_its_back() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let first = second_at(&mut ids, 0)?;
        let third = second_at(&mut ids, 2)?;
        track.add_clip(first.clone())?;
        track.add_clip(third)?;
        let mut second = second_at(&mut ids, 0)?;
        second.position = Timecode::new(1, 2)?;
        track.clips.insert(second.position, second.clone());
        let error = track.check_invariants();
        assert_eq!(
            error,
            Err(Error::Overlap {
                track: track.id(),
                a: first.id,
                b: second.id,
            })
        );
        assert_eq!(
            error.map_err(|error| error.to_string()),
            Err("piste TrackId(0) : les clips ClipId(1) et ClipId(5) se chevauchent".to_owned())
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_a_layer_on_a_track_of_another_kind() -> TestResult {
        let mut ids = IdGen::new();
        let mut video = track(&mut ids)?;
        let layer = layer_at(&mut ids, 0, 1)?;
        video.layers.insert(layer.range.start(), layer);
        assert_eq!(
            video.check_invariants(),
            Err(Error::WrongTrackKind {
                track: video.id(),
                kind: TrackKind::Video,
                expected: TrackKind::Text,
            })
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_a_layer_overlap_written_behind_its_back() -> TestResult {
        let mut ids = IdGen::new();
        let mut text = text_track(&mut ids)?;
        let first = layer_at(&mut ids, 0, 2)?;
        let second = layer_at(&mut ids, 1, 2)?;
        text.add_layer(first.clone())?;
        text.layers.insert(second.range.start(), second.clone());
        assert_eq!(
            text.check_invariants(),
            Err(Error::Layer(LayerError::LayerOverlap {
                track: text.id(),
                a: first.id,
                b: second.id,
            }))
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_a_transition_written_off_a_cut() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1)])?;
        let fade = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        };
        let cut = Timecode::new(1, 1)?;
        track.set_transition(cut, fade)?;
        // Le clip entrant part sans passer par `remove_clip`.
        track.clips.remove(&clips[1].position);
        assert_eq!(
            track.check_invariants(),
            Err(Error::NoCutAt {
                track: track.id(),
                at: cut,
            })
        );
        Ok(())
    }

    #[test]
    fn check_invariants_detects_a_transition_that_outgrew_its_clip() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1)])?;
        let cut = Timecode::new(1, 1)?;
        let mut fade = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 1)?,
        };
        track.set_transition(cut, fade.clone())?;
        fade.duration = Timecode::new(2, 1)?;
        track.transitions.insert(cut, fade.clone());
        assert_eq!(
            track.check_invariants(),
            Err(Error::TransitionTooLong {
                at: cut,
                max: Timecode::new(1, 1)?,
            })
        );
        fade.duration = Timecode::new(0, 1)?;
        track.transitions.insert(cut, fade.clone());
        assert_eq!(
            track.check_invariants(),
            Err(Error::EmptyRange {
                duration: fade.duration
            })
        );
        Ok(())
    }

    /// Une écriture de la piste, tirée au sort. Les instants sont des
    /// secondes entières dans une plage étroite pour que les clips soient
    /// souvent adjacents et les coupes souvent visées.
    #[derive(Debug, Clone, Copy)]
    enum Op {
        AddClip { at: i64, seconds: i64 },
        RemoveClip { pick: usize },
        SetTransition { at: i64, half_seconds: i64 },
        RemoveTransition { at: i64 },
    }

    fn any_op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (0..12i64, 1..=3i64).prop_map(|(at, seconds)| Op::AddClip { at, seconds }),
            (0..8usize).prop_map(|pick| Op::RemoveClip { pick }),
            (0..16i64, 1..=6i64)
                .prop_map(|(at, half_seconds)| Op::SetTransition { at, half_seconds }),
            (0..16i64).prop_map(|at| Op::RemoveTransition { at }),
        ]
    }

    /// Applique `op` ; un refus prévu par la règle laisse la piste telle
    /// quelle, tout autre échec est une faute.
    fn apply(track: &mut Track, ids: &mut IdGen, op: Op) -> TestResult {
        match op {
            Op::AddClip { at, seconds } => match track.add_clip(seconds_at(ids, at, seconds)?) {
                Ok(()) | Err(Error::Overlap { .. }) => Ok(()),
                Err(other) => Err(other),
            },
            Op::RemoveClip { pick } => {
                let placed: Vec<Timecode> = track.clips().keys().copied().collect();
                if let Some(start) = placed.get(pick % placed.len().max(1)) {
                    track.remove_clip_at(*start);
                }
                Ok(())
            }
            Op::SetTransition { at, half_seconds } => {
                let fade = Transition {
                    kind: TransitionKind::CrossFade,
                    duration: Timecode::new(half_seconds, 2)?,
                };
                match track.set_transition(Timecode::new(at, 1)?, fade) {
                    Ok(_) | Err(Error::NoCutAt { .. } | Error::TransitionTooLong { .. }) => Ok(()),
                    Err(other) => Err(other),
                }
            }
            Op::RemoveTransition { at } => {
                track.remove_transition(Timecode::new(at, 1)?);
                Ok(())
            }
        }
    }

    /// Oracle indépendant de `check_invariants` : les coupes sont lues sur
    /// la liste triée des clips, deux par deux, pas dans l'index.
    fn every_transition_joins_two_adjacent_clips(track: &Track) -> Result<(), TestCaseError> {
        let mut bounds = Vec::with_capacity(track.clips().len());
        for clip in track.clips().values() {
            bounds.push(clip.timeline_range()?);
        }
        for (&at, transition) in &track.transitions {
            let Some(cut) = bounds
                .windows(2)
                .find(|pair| pair[0].end() == at && pair[1].start() == at)
            else {
                return Err(TestCaseError::fail(format!(
                    "transition en {at:?} sans coupe"
                )));
            };
            let duration = transition.duration;
            prop_assert!(duration.num() > 0, "durée {duration:?} en {at:?}");
            prop_assert!(
                duration <= cut[0].duration(),
                "déborde du sortant en {at:?}"
            );
            prop_assert!(
                duration <= cut[1].duration(),
                "déborde de l'entrant en {at:?}"
            );
        }
        Ok(())
    }

    proptest! {
        #[test]
        fn every_transition_joins_two_adjacent_clips_after_any_sequence(
            ops in prop::collection::vec(any_op(), 0..64)
        ) {
            let mut ids = IdGen::new();
            let mut track = track(&mut ids)?;
            for op in ops {
                apply(&mut track, &mut ids, op)?;
                every_transition_joins_two_adjacent_clips(&track)?;
                prop_assert_eq!(track.check_invariants(), Ok(()));
            }
        }
    }
}
