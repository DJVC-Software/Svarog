//! Retirer un intervalle de toutes les pistes en refermant le trou : sur
//! chaque piste non verrouillée, ce qui joue dedans est retiré, les clips
//! rognés aux bornes (`lift`), puis ce qui suit avance de sa durée
//! (`remove`).
//!
//! Le verrou tient une piste hors du retrait comme hors du recul de
//! l'insertion : un lit musical reste en place et entier sous un montage
//! qui bouge. Chaque piste est jugée avant que la première ne soit écrite,
//! sur l'état d'avant le retrait : un clip que la fin de l'intervalle
//! traverse n'y commence pas encore à cette borne, son reste est donc jugé
//! à part, comme la moitié droite d'une scission par l'insertion.

use crate::error::Error;
use crate::range::TimeRange;
use crate::timeline::Timeline;
use crate::timeline::remove::lift::Lifting;
use crate::track::shift::shifted;

impl Timeline {
    /// Retire `range` de chaque piste non verrouillée et referme le trou :
    /// ce qui joue dans `range` est retiré, les clips rognés aux bornes
    /// comme par [`Timeline::lift`], puis tout ce qui commence à la fin de
    /// `range` ou après avance de sa durée — clips, transitions de leurs
    /// coupes, calques. Les pistes verrouillées restent en place et
    /// entières.
    ///
    /// Un calque entièrement dans `range` est retiré ; un calque qu'une
    /// borne traverse n'est pas rogné et reste en place. Les marqueurs et
    /// les régions ne bougent jamais : ils annotent des instants de la
    /// timeline, pas des clips.
    ///
    /// ```
    /// use std::num::NonZeroU32;
    ///
    /// use svarog_timeline::{
    ///     Clip, Error, FrameRate, MediaRef, TimeRange, Timecode, Timeline, TimelineSettings,
    ///     TrackKind,
    /// };
    ///
    /// # fn main() -> Result<(), Error> {
    /// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
    /// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
    /// let mut timeline = Timeline::new(settings);
    /// let video = timeline.add_track(TrackKind::Video, "V1")?;
    /// let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    /// let media = MediaRef {
    ///     id: timeline.fresh()?,
    ///     duration: Timecode::new(10, 1)?,
    ///     has_video: true,
    ///     audio_channels: 2,
    ///     frame_rate: Some(FrameRate::FPS_25),
    /// };
    /// // Six secondes d'image et de son posées à zéro ; [2, 4) en est
    /// // extrait sur les deux pistes.
    /// let zero = Timecode::new(0, 1)?;
    /// let six = TimeRange::new(zero, Timecode::new(6, 1)?)?;
    /// for track in [video, audio] {
    ///     let clip = Clip::new(timeline.fresh()?, &media, six, zero)?;
    ///     timeline.add_clip(track, clip)?;
    /// }
    /// timeline.extract(TimeRange::new(Timecode::new(2, 1)?, Timecode::new(2, 1)?)?)?;
    /// // Le trou est refermé : ce qui suivait a avancé de 2 s, sa source
    /// // intacte, et la timeline a raccourci d'autant.
    /// assert_eq!(timeline.duration(), Timecode::new(4, 1)?);
    /// assert!(timeline.gaps(video)?.is_empty());
    /// for (_, after) in timeline.clips_at(Timecode::new(2, 1)?) {
    ///     assert_eq!(after.source, TimeRange::new(Timecode::new(4, 1)?, Timecode::new(2, 1)?)?);
    /// }
    /// assert_eq!(timeline.clips_at(Timecode::new(2, 1)?).count(), 2);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Piste par piste dans l'ordre d'empilement : ce que le retrait refuse
    /// ([`Error::TransitionTooLong`], [`Error::Overflow`]),
    /// [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap) si un
    /// calque qui avance rattraperait un calque qu'une borne traverse,
    /// [`Error::Overflow`] si un clip, une coupe ou un calque avancé sort de
    /// l'étendue de [`Timecode`](crate::Timecode) ; [`Error::IdsExhausted`] après
    /// `2^64 − 1` identifiants. Rien n'est écrit sur refus.
    pub fn extract(&mut self, range: TimeRange) -> Result<(), Error> {
        self.range_on_grid(range)?;
        let delta = range.duration().checked_mul(-1)?;
        let mut plans: Vec<(usize, Lifting)> = Vec::new();
        for rank in (0..self.tracks.len()).filter(|&rank| !self.tracks[rank].locked) {
            let lifting = self.plan_lift(rank, range)?;
            for rest in lifting.after() {
                shifted(rest, delta)?;
            }
            self.check_close(rank, range)?;
            plans.push((rank, lifting));
        }
        for (rank, lifting) in plans {
            self.apply_lift(rank, lifting)?;
            self.close(rank, range)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::error::LayerError;
    use crate::marker::{Marker, MarkerColor};
    use crate::region::{Region, RegionKind};
    use crate::timecode::Timecode;
    use crate::timeline::remove::tests::{
        fade, layer_spans, span, spans, three_faded, track_mut, track_of,
    };
    use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
    use crate::track::TrackKind;
    use crate::track::tests::layer_at;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn extract_trims_at_both_bounds_on_every_track_and_closes_the_hole() -> TestResult {
        let mut timeline = timeline()?;
        let (video, [first, _, third]) = three_faded(&mut timeline)?;
        let (audio, whole) = placed(&mut timeline, 0, 6)?;
        timeline.extract(span(1, 5)?)?;
        assert_eq!(timeline.duration(), seconds(2)?);
        assert_eq!(spans(&timeline, video)?, [span(0, 1)?, span(1, 2)?]);
        assert_eq!(spans(&timeline, audio)?, [span(0, 1)?, span(1, 2)?]);
        let read = track_of(&timeline, video)?;
        let moved = read.clip_at(seconds(1)?).cloned();
        assert_eq!(
            moved.clone().map(|clip| (clip.id, clip.source)),
            Some((third.id, span(1, 2)?)),
            "rogné par le début, puis avancé de 4 s"
        );
        assert_eq!(
            read.transition_at(seconds(1)?),
            None,
            "les deux coupes ont disparu"
        );
        assert_eq!(
            read.clip_at(seconds(0)?).map(|clip| clip.id),
            Some(first.id)
        );
        let rests: Vec<_> = track_of(&timeline, audio)?
            .clips()
            .values()
            .cloned()
            .collect();
        assert_eq!(rests[0].id, whole.id);
        assert_ne!(rests[1].id, whole.id, "le reste d'après est neuf");
        assert_eq!(rests[1].source, span(5, 6)?);
        assert_eq!(timeline.remove_clip(third.id), moved, "l'index suit");
        assert_eq!(timeline.remove_clip(rests[1].id), Some(rests[1].clone()));
        timeline.check_invariants()
    }

    #[test]
    fn extract_moves_the_transitions_after_the_interval_and_drops_those_on_its_cuts() -> TestResult
    {
        let mut timeline = timeline()?;
        let (track, _) = three_faded(&mut timeline)?;
        let fourth = seconds_at(&mut timeline, 6, 2)?;
        timeline.add_clip(track, fourth)?;
        track_mut(&mut timeline, track)?.set_transition(seconds(6)?, fade(1, 4)?)?;
        timeline.extract(span(2, 4)?)?;
        let read = track_of(&timeline, track)?;
        assert_eq!(
            spans(&timeline, track)?,
            [span(0, 2)?, span(2, 4)?, span(4, 6)?]
        );
        assert_eq!(
            read.transition_at(seconds(2)?),
            None,
            "la coupe refermée est neuve"
        );
        assert_eq!(
            read.transition_at(seconds(4)?),
            Some(&fade(1, 4)?),
            "la coupe en 6 a avancé de 2 s"
        );
        assert_eq!(read.transition_at(seconds(6)?), None);
        timeline.check_invariants()
    }

    #[test]
    fn extract_skips_the_locked_tracks_and_moves_neither_markers_nor_regions() -> TestResult {
        let mut timeline = timeline()?;
        let (video, _) = three_faded(&mut timeline)?;
        let (locked, _) = placed(&mut timeline, 0, 6)?;
        track_mut(&mut timeline, locked)?.locked = true;
        let marker = Marker {
            id: timeline.fresh()?,
            at: seconds(3)?,
            label: "Vérifier".to_owned(),
            color: MarkerColor::Red,
            note: None,
        };
        timeline.markers_mut().insert(marker.clone())?;
        let region = Region {
            id: timeline.fresh()?,
            range: span(2, 5)?,
            label: "Chapitre".to_owned(),
            kind: RegionKind::Chapter,
        };
        timeline.regions_mut().insert(region.clone())?;
        timeline.extract(span(1, 5)?)?;
        assert_eq!(spans(&timeline, video)?, [span(0, 1)?, span(1, 2)?]);
        assert_eq!(spans(&timeline, locked)?, [span(0, 6)?], "le verrou tient");
        assert_eq!(timeline.duration(), seconds(6)?);
        assert_eq!(timeline.markers().iter().collect::<Vec<_>>(), [&marker]);
        assert_eq!(timeline.regions().iter().collect::<Vec<_>>(), [&region]);
        timeline.check_invariants()
    }

    #[test]
    fn extract_takes_the_layers_inside_and_leaves_the_crossed_ones_in_place() -> TestResult {
        let mut timeline = timeline()?;
        let text = timeline.add_track(TrackKind::Text, "T")?;
        for (at, seconds) in [(0, 2), (2, 1), (3, 2), (8, 1)] {
            let layer = layer_at(&mut timeline.ids, at, seconds)?;
            track_mut(&mut timeline, text)?.add_layer(layer)?;
        }
        timeline.extract(span(1, 4)?)?;
        assert_eq!(
            layer_spans(&timeline, text)?,
            [span(0, 2)?, span(3, 5)?, span(5, 6)?],
            "[2, 3) part, les deux traversés restent, [8, 9) avance de 3 s"
        );
        assert_eq!(timeline.duration(), seconds(6)?);
        timeline.check_invariants()
    }

    // La piste vidéo, jugée avant la piste texte, y a un clip que
    // l'intervalle traverse : sans le jugement préalable, elle serait
    // rognée et avancée avant le refus.
    #[test]
    fn extract_refused_on_any_track_writes_nothing_anywhere() -> TestResult {
        let mut timeline = timeline()?;
        let (video, _) = three_faded(&mut timeline)?;
        let text = timeline.add_track(TrackKind::Text, "T")?;
        for (at, seconds) in [(3, 2), (6, 1)] {
            let layer = layer_at(&mut timeline.ids, at, seconds)?;
            track_mut(&mut timeline, text)?.add_layer(layer)?;
        }
        let refused = timeline.extract(span(1, 4)?);
        assert!(
            matches!(refused, Err(Error::Layer(LayerError::LayerOverlap { .. }))),
            "[6, 7) avancé de 3 s tomberait sur [3, 5) : {refused:?}"
        );
        assert_eq!(
            spans(&timeline, video)?,
            [span(0, 2)?, span(2, 4)?, span(4, 6)?],
            "la piste vidéo, jugée avant, n'est ni rognée ni avancée"
        );
        assert_eq!(layer_spans(&timeline, text)?, [span(3, 5)?, span(6, 7)?]);
        timeline.check_invariants()
    }

    #[test]
    fn extract_beyond_the_end_or_of_an_empty_timeline_changes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        timeline.extract(span(0, 4)?)?;
        let (track, clip) = placed(&mut timeline, 0, 2)?;
        timeline.extract(span(2, 4)?)?;
        assert_eq!(spans(&timeline, track)?, [span(0, 2)?]);
        assert_eq!(timeline.remove_clip(clip.id), Some(clip));
        assert_eq!(timeline.duration(), Timecode::new(0, 1)?);
        timeline.check_invariants()
    }
}
