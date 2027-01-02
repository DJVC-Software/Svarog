//! Reculer ce qui commence à un instant ou après : clips, calques, et les
//! transitions de leurs coupes, réindexés par leur nouvel instant.
//!
//! C'est la moitié commune des opérations ripple : insérer (SV-032),
//! rogner (SV-035), refermer (SV-037). Ce qui commence en `at` ou après
//! recule de `delta`, ce qui commence avant ne bouge pas — un clip que `at`
//! traverse non plus, c'est à l'appelant de le scinder d'abord. Le recul se
//! calcule ([`Track::plan_shift`]) sans rien écrire, puis s'écrit
//! ([`Track::apply_shift`]) sans plus pouvoir refuser : une opération qui
//! recule plusieurs pistes juge tout avant d'écrire quoi que ce soit.

use std::ops::Bound::{Excluded, Unbounded};

use crate::clip::Clip;
use crate::error::Error;
use crate::range::TimeRange;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::track::Track;
use crate::transition::Transition;

/// Ce qu'un recul écrira sur la piste qui l'a calculé : ce qui commence en
/// `from` ou après, déjà à sa nouvelle place. À écrire sur cette piste
/// avant toute autre écriture, sans quoi il ne décrit plus son état.
#[derive(Debug)]
pub(crate) struct Shift {
    from: Timecode,
    clips: Vec<Clip>,
    transitions: Vec<(Timecode, Transition)>,
    layers: Vec<TextLayer>,
}

impl Shift {
    /// Les clips reculés, à leur nouvelle position : la timeline y suit son
    /// index par identifiant.
    pub(crate) fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// Les calques reculés, à leur nouvelle place : refermer un trou y
    /// prouve qu'aucun ne rattrape un calque qui reste (`close`).
    pub(crate) fn layers(&self) -> &[TextLayer] {
        &self.layers
    }
}

impl Track {
    /// Le recul de `delta` de tout ce qui commence en `at` ou après, calculé
    /// sans rien écrire.
    ///
    /// Les clips et les calques qui commencent en `at` ou après reculent de
    /// `delta`, et les transitions des coupes après `at` suivent leur clip
    /// entrant. La transition posée en `at` même ne suit pas : sa coupe
    /// joint un clip qui reste à un clip qui part et n'existe plus après le
    /// recul ; elle est retirée, comme avec le clip qui la quitte
    /// ([`Track::remove_clip_at`]).
    ///
    /// `delta` positif recule, négatif avance. Ce qui recule ne rattrape
    /// jamais ce qui reste ; ce qui avance le peut, et c'est à
    /// [`Track::plan_close`] de prouver qu'il y a la place.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la nouvelle position ou la nouvelle fin d'un
    /// clip ou d'un calque sort de l'étendue de [`Timecode`].
    pub(crate) fn plan_shift(&self, at: Timecode, delta: Timecode) -> Result<Shift, Error> {
        let clips = self
            .clips
            .range(at..)
            .map(|(_, clip)| shifted(clip, delta))
            .collect::<Result<_, _>>()?;
        let transitions = self
            .transitions
            .range((Excluded(at), Unbounded))
            .map(|(cut, transition)| Ok((cut.checked_add(delta)?, transition.clone())))
            .collect::<Result<_, Error>>()?;
        let layers = self
            .layers
            .range(at..)
            .map(|(_, layer)| shifted_layer(layer, delta))
            .collect::<Result<_, _>>()?;
        Ok(Shift {
            from: at,
            clips,
            transitions,
            layers,
        })
    }

    /// Écrit un recul calculé par [`Track::plan_shift`] sur cette piste :
    /// ce qui commence en `from` ou après quitte les index, la transition
    /// en `from` comprise, et revient à sa nouvelle place.
    pub(crate) fn apply_shift(&mut self, shift: Shift) {
        let Shift {
            from,
            clips,
            transitions,
            layers,
        } = shift;
        self.clips.split_off(&from);
        self.transitions.split_off(&from);
        self.layers.split_off(&from);
        self.clips
            .extend(clips.into_iter().map(|clip| (clip.position, clip)));
        self.transitions.extend(transitions);
        self.layers
            .extend(layers.into_iter().map(|layer| (layer.range.start(), layer)));
        debug_assert_eq!(self.check_invariants(), Ok(()));
    }
}

/// `clip` posé `delta` plus loin, si son intervalle y tient encore.
///
/// # Errors
///
/// [`Error::Overflow`] si la nouvelle position ou la nouvelle fin sort de
/// l'étendue de [`Timecode`] ; [`Error::ZeroSpeed`] si le clip n'a pas
/// d'intervalle, ce qu'un clip posé n'est jamais.
pub(crate) fn shifted(clip: &Clip, delta: Timecode) -> Result<Clip, Error> {
    let moved = Clip {
        position: clip.position.checked_add(delta)?,
        ..clip.clone()
    };
    moved.timeline_range()?;
    Ok(moved)
}

/// `layer` visible `delta` plus tard, si son intervalle y tient encore.
fn shifted_layer(layer: &TextLayer, delta: Timecode) -> Result<TextLayer, Error> {
    let start = layer.range.start().checked_add(delta)?;
    let mut moved = layer.clone();
    moved.range = TimeRange::new(start, layer.range.duration())?;
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use crate::error::Operation;
    use crate::ids::IdGen;
    use crate::track::tests::{layer_at, second_at, seconds_at, text_track, tiled, track};
    use crate::transition::TransitionKind;

    use super::*;

    type TestResult = Result<(), Error>;

    fn seconds(num: i64) -> Result<Timecode, Error> {
        Timecode::new(num, 1)
    }

    /// Instants de début des clips, dans l'ordre de l'index.
    fn starts(track: &Track) -> Vec<Timecode> {
        track.clips().keys().copied().collect()
    }

    #[test]
    fn shift_moves_what_starts_at_or_after_the_instant_and_nothing_before() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1), (3, 1)])?;
        let shift = track.plan_shift(seconds(1)?, seconds(2)?)?;
        assert_eq!(
            shift.clips().iter().map(|clip| clip.id).collect::<Vec<_>>(),
            [clips[1].id, clips[2].id],
            "les deux qui commencent en 1 ou après"
        );
        assert_eq!(
            starts(&track),
            [seconds(0)?, seconds(1)?, seconds(3)?],
            "rien d'écrit"
        );
        track.apply_shift(shift);
        assert_eq!(starts(&track), [seconds(0)?, seconds(3)?, seconds(5)?]);
        let moved = track.clips().get(&seconds(3)?).cloned();
        assert_eq!(
            moved.clone().map(|clip| clip.id),
            Some(clips[1].id),
            "la clé est la position"
        );
        assert_eq!(
            moved.map(|clip| clip.source),
            Some(clips[1].source),
            "la source ne bouge pas"
        );
        track.check_invariants()
    }

    #[test]
    fn shift_leaves_a_clip_that_starts_before_the_instant_even_if_it_ends_after() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 3), (3, 1)])?;
        let shift = track.plan_shift(seconds(1)?, seconds(1)?)?;
        track.apply_shift(shift);
        assert_eq!(
            track.clips().get(&seconds(0)?),
            Some(&clips[0]),
            "traversé, pas scindé"
        );
        assert_eq!(starts(&track), [seconds(0)?, seconds(4)?]);
        track.check_invariants()
    }

    #[test]
    fn shift_reindexes_transitions_by_their_new_cut_and_drops_the_one_on_the_instant() -> TestResult
    {
        let mut ids = IdGen::new();
        let (mut track, _) = tiled(&mut ids, &[(0, 1), (1, 1), (2, 1)])?;
        let fade = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        };
        track.set_transition(seconds(1)?, fade.clone())?;
        track.set_transition(seconds(2)?, fade.clone())?;
        let shift = track.plan_shift(seconds(1)?, Timecode::new(1, 2)?)?;
        track.apply_shift(shift);
        assert_eq!(
            track.transition_at(seconds(1)?),
            None,
            "sa coupe n'existe plus"
        );
        assert_eq!(
            track.transition_at(seconds(2)?),
            None,
            "partie avec sa coupe"
        );
        assert_eq!(
            track.transition_at(Timecode::new(5, 2)?),
            Some(&fade),
            "la coupe entre les deux clips reculés a reculé avec eux"
        );
        assert_eq!(track.transitions.len(), 1);
        track.check_invariants()
    }

    #[test]
    fn shift_moves_the_layers_of_a_text_track_and_keeps_one_that_straddles_the_instant()
    -> TestResult {
        let mut ids = IdGen::new();
        let mut track = text_track(&mut ids)?;
        for (at, seconds) in [(0, 2), (2, 1), (4, 1)] {
            track.add_layer(layer_at(&mut ids, at, seconds)?)?;
        }
        track.add_clip(second_at(&mut ids, 2)?)?;
        let shift = track.plan_shift(seconds(1)?, seconds(3)?)?;
        track.apply_shift(shift);
        let seen: Vec<TimeRange> = track.layers().map(|layer| layer.range).collect();
        let span = |start, end| TimeRange::between(seconds(start)?, seconds(end)?);
        assert_eq!(seen, [span(0, 2)?, span(5, 6)?, span(7, 8)?]);
        assert_eq!(starts(&track), [seconds(5)?], "le clip recule autant");
        track.check_invariants()
    }

    #[test]
    fn plan_shift_refuses_a_clip_whose_new_end_leaves_the_type_and_writes_nothing() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let mut last = seconds_at(&mut ids, 0, 1)?;
        last.position = Timecode::new(i64::MAX - 1, 1)?;
        track.add_clip(last.clone())?;
        track.add_clip(second_at(&mut ids, 0)?)?;
        let widest = Timecode::new(i64::MAX, 1)?;
        assert_eq!(
            track.plan_shift(seconds(0)?, seconds(1)?).map(|_| ()),
            Err(Error::Overflow {
                operation: Operation::Add(widest, seconds(1)?),
            }),
            "la position tient, la fin non"
        );
        assert_eq!(starts(&track), [seconds(0)?, last.position], "rien d'écrit");
        assert_eq!(
            shifted(&last, seconds(1)?).map(|_| ()),
            Err(Error::Overflow {
                operation: Operation::Add(widest, seconds(1)?),
            })
        );
        track.check_invariants()
    }
}
