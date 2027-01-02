//! Faire glisser la source d'un clip sous sa place : le clip joue une autre
//! partie du média, au même endroit de la piste et pour la même durée.
//!
//! La géométrie est celle de [`Clip::slipped`] : `delta` est un temps de
//! la source, et la source reste dans le média, que l'appelant passe. Sur
//! la piste, rien ne change — ni la position, ni la durée, ni les voisins,
//! ni les coupes : les transitions des deux coupes du clip, que le retrait
//! emporte, sont reposées telles quelles, puisque les clips qu'elles
//! fondent durent autant qu'avant. L'index par identifiant ne change pas
//! non plus, la pose le réécrivant à la même place. Un clip lié (`links`)
//! glisse avec ses membres, du même `delta`, chacun dans son média ; tout
//! est jugé avant la première écriture, rien n'est écrit sur refus, et le
//! refus d'un autre membre que le clip nommé arrive enveloppé
//! (`links::propagated`).

use crate::catalog::MediaLookup;
use crate::clip::Clip;
use crate::error::Error;
use crate::ids::ClipId;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Located;
use crate::timeline::links::propagated;
use crate::track::{Track, stored_range};
use crate::transition::Transition;

/// Ce qu'un slip écrira sur une piste : le clip glissé, et les
/// transitions de ses deux coupes à reposer.
type Plan = (usize, Clip, Vec<(Timecode, Transition)>);

impl Timeline {
    /// Fait glisser de `delta` la source du clip `clip` dans son média,
    /// sans rien changer sur la piste : le clip joue `[début + delta,
    /// fin + delta)` de la source au même endroit et pour la même durée.
    /// `media` donne le média du clip, que la timeline ne garde pas — sa
    /// durée borne la source — : le sien ([`MediaRef`](crate::MediaRef)),
    /// ou un [`MediaCatalog`](crate::MediaCatalog) quand le clip est lié à
    /// des clips d'autres médias.
    ///
    /// `delta` est un temps de la source, pas de la piste : à vitesse 2,
    /// une seconde de `delta` est une seconde de source, et la place sur
    /// la piste ne bouge pas. Les transitions des deux coupes du clip
    /// restent. Un `delta` nul ne change rien. Un clip lié glisse avec ses
    /// membres, du même `delta`, chacun dans son média.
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
    /// let media = MediaRef {
    ///     id: timeline.fresh()?,
    ///     duration: Timecode::new(10, 1)?,
    ///     has_video: true,
    ///     audio_channels: 0,
    ///     frame_rate: Some(FrameRate::FPS_25),
    /// };
    /// // Les secondes 2 à 6 du média, posées à zéro.
    /// let zero = Timecode::new(0, 1)?;
    /// let source = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(4, 1)?)?;
    /// let clip = Clip::new(timeline.fresh()?, &media, source, zero)?;
    /// timeline.add_clip(video, clip.clone())?;
    /// // Glissée de 3 s : le clip joue les secondes 5 à 9, à la même place.
    /// timeline.slip(clip.id, Timecode::new(3, 1)?, &media)?;
    /// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
    /// let slipped = track.clip_at(zero).ok_or(Error::NoClipAt { track: video, at: zero })?;
    /// assert_eq!(slipped.source, TimeRange::new(Timecode::new(5, 1)?, Timecode::new(4, 1)?)?);
    /// assert_eq!(slipped.timeline_range()?, clip.timeline_range()?);
    /// // Deux secondes de plus sortiraient du média : refus, rien n'a bougé.
    /// let refused = timeline.slip(clip.id, Timecode::new(2, 1)?, &media);
    /// assert!(matches!(refused, Err(Error::SourceExhausted { .. })));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Pour le clip, puis pour chaque membre dans
    /// [`LinkError::LinkFailed`](crate::LinkError::LinkFailed), qui le
    /// nomme : [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée ;
    /// [`Error::WrongMedia`] si le média reçu n'est pas le sien,
    /// [`Error::UnknownMedia`] si le catalogue ne le porte pas ;
    /// [`Error::SourceExhausted`] si la source glissée commencerait avant
    /// zéro ou finirait après la durée du média ; [`Error::Overflow`] si
    /// une borne de la source sort de l'étendue de [`Timecode`]. Rien
    /// n'est écrit sur refus, sur aucun membre.
    pub fn slip(
        &mut self,
        clip: ClipId,
        delta: Timecode,
        media: &impl MediaLookup,
    ) -> Result<(), Error> {
        if delta.num() == 0 {
            // Rien à écrire ; le clip et le verrou de sa piste se jugent
            // quand même.
            return self.located(clip).map(drop);
        }
        let members = self.members_of(clip);
        let mut plans: Vec<Plan> = Vec::with_capacity(members.len());
        for member in members {
            plans.push(propagated(
                clip,
                member,
                self.plan_slip(member, delta, media),
            )?);
        }
        for (rank, slipped, kept) in plans {
            let track = self.tracks[rank].id();
            self.take_clip(slipped.id)
                .ok_or(Error::ClipIndexMismatch { clip: slipped.id })?;
            self.place(track, slipped)?;
            for (cut, transition) in kept {
                self.tracks[rank].set_transition(cut, transition)?;
            }
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Juge le glissement de `member` dans son média, sans rien écrire.
    ///
    /// # Errors
    ///
    /// Ceux de [`Timeline::slip`] pour le clip nommé.
    fn plan_slip(
        &self,
        member: ClipId,
        delta: Timecode,
        media: &impl MediaLookup,
    ) -> Result<Plan, Error> {
        let Located { rank, whole } = self.located(member)?;
        let slipped = whole.slipped(delta, media.media_of(&whole)?)?;
        Ok((rank, slipped, transitions_of(&self.tracks[rank], &whole)))
    }
}

/// Les transitions des deux coupes de `whole`, telles quelles : ses deux
/// bornes ne bougent pas.
fn transitions_of(track: &Track, whole: &Clip) -> Vec<(Timecode, Transition)> {
    let played = stored_range(whole);
    [played.start(), played.end()]
        .into_iter()
        .filter_map(|cut| {
            track
                .transition_at(cut)
                .map(|transition| (cut, transition.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::media_ref::MediaRef;
    use crate::range::TimeRange;
    use crate::ratio::Ratio;
    use crate::timeline::reposition::tests::{
        clips_of, exhausted, fade, faded, media, span, spans, three, track_mut, track_of,
    };
    use crate::timeline::tests::{placed, seconds, timeline};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn slip_moves_the_source_and_keeps_the_place_and_the_neighbours() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [first, middle, last], media) = three(&mut timeline)?;
        let was = spans(&timeline, track)?;
        timeline.slip(middle.id, seconds(1)?, &media)?;
        let clips = clips_of(&timeline, track)?;
        assert_eq!(
            clips[1].source,
            span(2, 5)?,
            "la source avance d'une seconde"
        );
        assert_eq!(
            clips[1].timeline_range()?,
            middle.timeline_range()?,
            "la place sur la piste ne change pas"
        );
        assert_eq!(spans(&timeline, track)?, was, "ni celle des voisins");
        assert_eq!((clips[0].clone(), clips[2].clone()), (first, last));
        timeline.slip(middle.id, seconds(-2)?, &media)?;
        assert_eq!(clips_of(&timeline, track)?[1].source, span(0, 3)?);
        assert_eq!(
            timeline.remove_clip(middle.id).map(|clip| clip.position),
            Some(middle.position),
            "l'index le trouve à la même place"
        );
        timeline.check_invariants()
    }

    #[test]
    fn slip_keeps_the_transitions_on_both_cuts() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = faded(&mut timeline)?;
        timeline.slip(middle.id, seconds(-1)?, &media)?;
        let placed = track_of(&timeline, track)?;
        assert_eq!(placed.transition_at(seconds(2)?), Some(&fade(1, 2)?));
        assert_eq!(placed.transition_at(seconds(5)?), Some(&fade(1, 4)?));
        timeline.check_invariants()
    }

    #[test]
    fn slip_at_a_fractional_speed_moves_the_source_by_delta_alone() -> TestResult {
        // Deux secondes de source à 5/4 posées en 2 s — quarante trames de
        // piste : un tick de 1001/48000 s de delta est un tick de source,
        // quelle que soit la vitesse, et la place sur la piste ne bouge
        // pas. Le delta d'un glissement de source est le seul écart que la
        // règle de la trame ne contraint pas (SV-266) : il ne déplace
        // aucune borne de piste.
        let mut timeline = timeline()?;
        let (track, mut fast) = placed(&mut timeline, 2, 2)?;
        assert_eq!(timeline.remove_clip(fast.id), Some(fast.clone()));
        fast.speed = Ratio::new(5, 4)?;
        timeline.add_clip(track, fast.clone())?;
        let media = media(fast.media, 3)?;
        let tick = Timecode::new(1_001, 48_000)?;
        timeline.slip(fast.id, tick, &media)?;
        let clip = &clips_of(&timeline, track)?[0];
        assert_eq!(clip.source, TimeRange::new(tick, seconds(2)?)?);
        assert_eq!(clip.timeline_range()?, fast.timeline_range()?);
        assert_eq!(clip.speed, fast.speed, "la vitesse ne change pas");
        timeline.check_invariants()
    }

    #[test]
    fn slip_refuses_a_source_pushed_out_of_the_media_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = three(&mut timeline)?;
        let was = track_of(&timeline, track)?.clone();
        assert_eq!(
            timeline.slip(middle.id, seconds(3)?, &media),
            Err(exhausted(&middle)),
            "la source finit à 4 s dans un média de 6 s : trois secondes de plus la dépassent"
        );
        assert_eq!(
            timeline.slip(middle.id, seconds(-2)?, &media),
            Err(exhausted(&middle)),
            "la source commence à 1 s : deux secondes plus tôt est avant zéro"
        );
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.check_invariants()
    }

    #[test]
    fn slip_refuses_a_locked_track_an_unknown_clip_and_another_media() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = three(&mut timeline)?;
        let was = track_of(&timeline, track)?.clone();
        let unknown: ClipId = timeline.fresh()?;
        assert_eq!(
            timeline.slip(unknown, seconds(1)?, &media),
            Err(Error::UnknownClip { clip: unknown })
        );
        let other = MediaRef {
            id: timeline.fresh()?,
            ..media
        };
        assert_eq!(
            timeline.slip(middle.id, seconds(1)?, &other),
            Err(Error::WrongMedia {
                clip: middle.id,
                media: other.id,
                expected: media.id,
            })
        );
        track_mut(&mut timeline, track)?.locked = true;
        assert_eq!(
            timeline.slip(middle.id, seconds(1)?, &media),
            Err(Error::TrackLocked { track })
        );
        track_mut(&mut timeline, track)?.locked = false;
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.check_invariants()
    }

    #[test]
    fn slip_by_a_zero_delta_changes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = faded(&mut timeline)?;
        let was = track_of(&timeline, track)?.clone();
        timeline.slip(middle.id, seconds(0)?, &media)?;
        assert_eq!(track_of(&timeline, track)?, &was);
        timeline.check_invariants()
    }
}
