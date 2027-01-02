//! Refermer un trou : ce qui commence à sa fin ou après avance de sa
//! durée, et les calques entièrement dedans partent avec lui.
//!
//! C'est le recul de `shift` à l'envers, pour les retraits ripple (SV-037),
//! avec ce que le recul n'avait pas à prouver : ce qui avance peut
//! rattraper ce qui reste. Pour les clips, la preuve est à l'appelant, qui
//! vient de retirer le clip du trou ou d'y rogner les clips aux bornes :
//! rien n'y reste qu'un clip avancé puisse rattraper. Pour les calques,
//! que rien ne rogne, la preuve est ici : un calque entièrement dans le
//! trou part avec lui, un calque qu'une borne traverse reste en place, et
//! si un calque qui avance le rattrapait, le plan est refusé sans rien
//! écrire.

use crate::clip::Clip;
use crate::error::{Error, LayerError};
use crate::range::TimeRange;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::track::Track;
use crate::track::shift::Shift;

/// Ce que refermer un trou écrira sur la piste qui l'a calculé : les
/// calques qui partent, par instant de début, et l'avance de ce qui
/// commence à la fin du trou ou après. À écrire sur cette piste avant toute
/// autre écriture, sans quoi il ne décrit plus son état.
#[derive(Debug)]
pub(crate) struct Closing {
    dropped: Vec<Timecode>,
    shift: Shift,
}

impl Closing {
    /// Les clips avancés, à leur nouvelle position : la timeline y suit son
    /// index par identifiant.
    pub(crate) fn clips(&self) -> &[Clip] {
        self.shift.clips()
    }
}

impl Track {
    /// L'avance, de la durée de `gap`, de tout ce qui commence à sa fin ou
    /// après, et le retrait des calques entièrement dans `gap`, calculés
    /// sans rien écrire.
    ///
    /// Les clips de `gap` sont l'affaire de l'appelant, qui les retire ou
    /// les rogne aux bornes avant d'écrire : un clip qui avance ne rattrape
    /// ainsi jamais un clip qui reste. Un calque qu'une borne de `gap`
    /// traverse n'est pas rogné et reste en place.
    ///
    /// # Errors
    ///
    /// [`LayerError::LayerOverlap`] si un calque qui avance rattraperait un
    /// calque qui reste ; [`Error::Overflow`] si la nouvelle position d'un
    /// clip, d'une coupe ou d'un calque sort de l'étendue de [`Timecode`].
    pub(crate) fn plan_close(&self, gap: TimeRange) -> Result<Closing, Error> {
        let delta = gap.duration().checked_mul(-1)?;
        let shift = self.plan_shift(gap.end(), delta)?;
        let (dropped, kept) = self.layers_of_gap(gap);
        for moved in shift.layers() {
            if let Some(caught) = kept.iter().find(|kept| kept.range.overlaps(&moved.range)) {
                return Err(LayerError::LayerOverlap {
                    track: self.id,
                    a: caught.id,
                    b: moved.id,
                }
                .into());
            }
        }
        Ok(Closing { dropped, shift })
    }

    /// Écrit ce que [`Track::plan_close`] a calculé sur cette piste : les
    /// calques du trou partent, puis ce qui commence à sa fin ou après
    /// avance ([`Track::apply_shift`]).
    pub(crate) fn apply_close(&mut self, closing: Closing) {
        let Closing { dropped, shift } = closing;
        for start in dropped {
            self.layers.remove(&start);
        }
        self.apply_shift(shift);
    }

    /// Les calques que le trou concerne : ceux qui partent, par instant de
    /// début, et ceux qui restent et qu'un calque avancé pourrait
    /// rattraper — le dernier à commencer avant le trou, et celui que sa
    /// fin traverse. Un calque avancé atterrit à la fin du trou ou après,
    /// au-delà de tout autre calque qui reste.
    fn layers_of_gap(&self, gap: TimeRange) -> (Vec<Timecode>, Vec<&TextLayer>) {
        let mut dropped = Vec::new();
        let mut kept: Vec<&TextLayer> = self
            .layers
            .range(..gap.start())
            .next_back()
            .map(|(_, layer)| layer)
            .into_iter()
            .collect();
        for (start, layer) in self.layers.range(gap.start()..gap.end()) {
            if layer.range.end() <= gap.end() {
                dropped.push(*start);
            } else {
                kept.push(layer);
            }
        }
        (dropped, kept)
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::track::tests::{layer_at, second_at, text_track, tiled, track};
    use crate::transition::{Transition, TransitionKind};

    use super::*;

    type TestResult = Result<(), Error>;

    fn seconds(num: i64) -> Result<Timecode, Error> {
        Timecode::new(num, 1)
    }

    /// `[start, end)` en secondes entières.
    fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
        TimeRange::between(seconds(start)?, seconds(end)?)
    }

    /// Instants de début des clips, dans l'ordre de l'index.
    fn starts(track: &Track) -> Vec<Timecode> {
        track.clips().keys().copied().collect()
    }

    fn layer_spans(track: &Track) -> Vec<TimeRange> {
        track.layers().map(|layer| layer.range).collect()
    }

    #[test]
    fn close_advances_what_starts_at_the_end_of_the_gap_with_its_transitions() -> TestResult {
        let mut ids = IdGen::new();
        let (mut track, clips) = tiled(&mut ids, &[(0, 1), (1, 1), (2, 1), (3, 1)])?;
        let fade = Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        };
        for at in [1, 2, 3] {
            track.set_transition(seconds(at)?, fade.clone())?;
        }
        assert_eq!(track.remove_clip_at(seconds(1)?), Some(clips[1].clone()));
        let closing = track.plan_close(span(1, 2)?)?;
        assert_eq!(
            closing
                .clips()
                .iter()
                .map(|clip| clip.id)
                .collect::<Vec<_>>(),
            [clips[2].id, clips[3].id]
        );
        assert_eq!(
            starts(&track),
            [seconds(0)?, seconds(2)?, seconds(3)?],
            "rien d'écrit"
        );
        track.apply_close(closing);
        assert_eq!(starts(&track), [seconds(0)?, seconds(1)?, seconds(2)?]);
        assert_eq!(
            track.transition_at(seconds(2)?),
            Some(&fade),
            "la coupe en 3 a avancé avec ses deux clips"
        );
        assert_eq!(
            track.transition_at(seconds(1)?),
            None,
            "la coupe refermée est neuve"
        );
        assert_eq!(track.transition_at(seconds(3)?), None);
        track.check_invariants()
    }

    #[test]
    fn close_drops_the_layers_inside_the_gap_and_keeps_those_a_bound_crosses() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = text_track(&mut ids)?;
        for (at, seconds) in [(0, 2), (3, 1), (4, 1), (5, 2), (8, 1)] {
            track.add_layer(layer_at(&mut ids, at, seconds)?)?;
        }
        track.apply_close(track.plan_close(span(1, 6)?)?);
        assert_eq!(
            layer_spans(&track),
            [span(0, 2)?, span(3, 4)?, span(5, 7)?],
            "[3, 4) et [4, 5) partent, les deux traversés restent, [8, 9) avance de 5 s entre eux"
        );
        track.check_invariants()
    }

    #[test]
    fn close_refuses_a_layer_that_would_catch_up_with_one_a_bound_crosses() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = text_track(&mut ids)?;
        let crossed = layer_at(&mut ids, 3, 2)?;
        let following = layer_at(&mut ids, 6, 1)?;
        track.add_layer(crossed.clone())?;
        track.add_layer(following.clone())?;
        let overlap = Err(Error::Layer(LayerError::LayerOverlap {
            track: track.id(),
            a: crossed.id,
            b: following.id,
        }));
        assert_eq!(
            track.plan_close(span(2, 4)?).map(drop),
            overlap,
            "traversé par la fin : [6, 7) avancé de 2 s tomberait sur [3, 5)"
        );
        assert_eq!(
            track.plan_close(span(4, 6)?).map(drop),
            overlap,
            "traversé par le début : de même"
        );
        assert_eq!(
            layer_spans(&track),
            [span(3, 5)?, span(6, 7)?],
            "rien d'écrit"
        );
        track.apply_close(track.plan_close(span(1, 3)?)?);
        assert_eq!(
            layer_spans(&track),
            [span(1, 3)?, span(4, 5)?],
            "un trou avant les deux : les deux avancent"
        );
        track.check_invariants()
    }

    #[test]
    fn close_lets_an_advanced_layer_touch_the_one_before_the_gap_but_not_enter_it() -> TestResult {
        let mut ids = IdGen::new();
        let mut track = text_track(&mut ids)?;
        track.add_layer(layer_at(&mut ids, 0, 2)?)?;
        track.add_layer(layer_at(&mut ids, 4, 1)?)?;
        track.add_clip(second_at(&mut ids, 4)?)?;
        track.apply_close(track.plan_close(span(2, 4)?)?);
        assert_eq!(layer_spans(&track), [span(0, 2)?, span(2, 3)?], "adjacents");
        assert_eq!(starts(&track), [seconds(2)?], "le clip avance autant");
        assert!(
            matches!(
                track.plan_close(span(1, 2)?),
                Err(Error::Layer(LayerError::LayerOverlap { .. }))
            ),
            "une seconde de plus : [2, 3) entrerait dans [0, 2)"
        );
        assert_eq!(
            layer_spans(&track),
            [span(0, 2)?, span(2, 3)?],
            "rien d'écrit"
        );
        track.check_invariants()
    }

    #[test]
    fn plan_close_refuses_a_position_that_would_leave_the_type_and_writes_nothing() -> TestResult {
        // 2^16 et 2^16 + 1 sont premiers entre eux : 3/65536 − 1/65537 a un
        // dénominateur qui dépasse u32.
        let mut ids = IdGen::new();
        let mut track = track(&mut ids)?;
        let mut fine = second_at(&mut ids, 0)?;
        fine.position = Timecode::new(3, 65_536)?;
        track.add_clip(fine.clone())?;
        let gap = TimeRange::new(Timecode::new(1, 65_537)?, Timecode::new(1, 65_537)?)?;
        assert!(
            matches!(track.plan_close(gap), Err(Error::Overflow { .. })),
            "la position avancée n'a pas de base sous u32"
        );
        assert_eq!(starts(&track), [fine.position], "rien d'écrit");
        track.check_invariants()
    }
}
