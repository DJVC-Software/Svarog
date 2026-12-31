//! Retirer un intervalle d'une piste sans rien déplacer : le trou reste.
//!
//! La piste dit ce que l'intervalle touche et ce qu'il en reste
//! ([`Track::covered_by`]) et les transitions qui y survivent
//! ([`Track::transitions_kept`]) — la lecture de l'écrasement, qui n'est
//! qu'un retrait suivi d'une pose ([`Timeline::overwrite`]). Ici, l'état,
//! en deux temps : [`Timeline::plan_lift`] juge sans rien écrire,
//! [`Timeline::apply_lift`] écrit ce qui a été jugé — chaque clip touché
//! est retiré, ses restes reposés, le second sous un identifiant neuf comme
//! la moitié droite d'une scission, et les transitions des coupes qui
//! restent reposées, par les écritures de `clips`, qui tiennent l'index par
//! identifiant. Un clip dont rien ne reste quitte son groupe de liens ; un
//! reste qui garde l'identifiant y reste. `extract` juge ainsi chaque
//! piste avant d'écrire la première.

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::{Covered, stored_range};
use crate::transition::Transition;

/// Ce qu'un retrait d'intervalle écrira sur une piste : les clips touchés
/// avec leurs restes, et les transitions à reposer sur les coupes qui
/// restent.
#[derive(Debug)]
pub(crate) struct Lifting {
    covered: Vec<Covered>,
    kept: Vec<(Timecode, Transition)>,
}

impl Lifting {
    /// Les restes qui joueront après l'intervalle, à leur place d'avant :
    /// `extract` prouve qu'ils pourront avancer avant d'écrire.
    pub(super) fn after(&self) -> impl Iterator<Item = &Clip> {
        self.covered.iter().filter_map(|piece| piece.after.as_ref())
    }
}

impl Timeline {
    /// Retire de la piste `track` ce qui joue dans `range`, sans rien
    /// déplacer : le trou reste, et la durée de la timeline ne change que
    /// si `range` couvrait sa fin.
    ///
    /// Un clip entièrement dans `range` est retiré ; un clip qu'une borne
    /// traverse est rogné de ce côté, sa source rognée de la durée retirée
    /// fois sa vitesse, en rationnel exact ; un clip qui contient `range`
    /// est scindé en deux restes, le second sous un identifiant neuf. Une
    /// transition sur une coupe qui disparaît part avec elle ; une
    /// transition sur la coupe qui reste à un clip rogné y reste. Les
    /// calques d'une piste texte restent en place : `lift` retire des
    /// clips et ne déplace rien. Un clip lié dont rien ne reste quitte son
    /// groupe ; rogné, il y reste.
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
    /// // Six secondes posées à zéro ; [2, 4) en est retiré.
    /// let zero = Timecode::new(0, 1)?;
    /// let six = TimeRange::new(zero, Timecode::new(6, 1)?)?;
    /// let talk = Clip::new(timeline.fresh()?, &media, six, zero)?;
    /// timeline.add_clip(video, talk.clone())?;
    /// let hole = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(2, 1)?)?;
    /// timeline.lift(video, hole)?;
    /// // Le trou reste, la durée aussi ; ce qui suit n'a pas bougé.
    /// assert_eq!(timeline.gaps(video)?, [hole]);
    /// assert_eq!(timeline.duration(), Timecode::new(6, 1)?);
    /// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
    /// let at = hole.end();
    /// let after = track.clip_at(at).ok_or(Error::NoClipAt { track: video, at })?;
    /// assert_ne!(after.id, talk.id, "le reste d'après est neuf");
    /// assert_eq!(after.source, TimeRange::new(at, Timecode::new(2, 1)?)?);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si la piste est verrouillée ;
    /// [`Error::TransitionTooLong`] si une transition posée sur la coupe
    /// qui reste à un clip rogné dure plus que son reste : elle n'est ni
    /// raccourcie ni retirée en silence ; [`Error::Overflow`] si une borne
    /// dans la source, ou la durée d'un reste, sort de l'étendue de
    /// [`Timecode`] ; [`Error::IdsExhausted`] après `2^64 − 1`
    /// identifiants. Rien n'est écrit sur refus.
    pub fn lift(&mut self, track: TrackId, range: TimeRange) -> Result<(), Error> {
        self.range_on_grid(range)?;
        self.lift_on(track, range)
    }

    /// Retire le clip `clip` de sa piste en laissant son trou : ce que
    /// [`Timeline::lift`] fait de l'intervalle qu'il occupe, sans juger cet
    /// intervalle sur la trame. L'appelant n'a écrit aucun instant ; un clip
    /// posé hors trame avant SV-266, que [`Timeline::validate`] nomme, se
    /// lève donc comme [`Timeline::ripple_delete`] le retire (`frames.rs`,
    /// « Où la règle est »).
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si sa piste est verrouillée. Rien n'est écrit
    /// sur refus.
    pub(crate) fn lift_clip(&mut self, clip: ClipId) -> Result<(), Error> {
        let (track, placed) = self.clip(clip).ok_or(Error::UnknownClip { clip })?;
        let range = stored_range(placed);
        self.lift_on(track, range)
    }

    /// [`Timeline::lift`], l'intervalle jugé sur la trame ou dispensé de
    /// l'être.
    ///
    /// # Errors
    ///
    /// Ceux de [`Timeline::lift`], hors la trame.
    fn lift_on(&mut self, track: TrackId, range: TimeRange) -> Result<(), Error> {
        let rank = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        if self.tracks[rank].locked {
            return Err(Error::TrackLocked { track });
        }
        let lifting = self.plan_lift(rank, range)?;
        self.apply_lift(rank, lifting)
    }

    /// Ce que le retrait de `range` de la piste de rang `rank` écrira, jugé
    /// sans rien écrire.
    ///
    /// # Errors
    ///
    /// [`Error::TransitionTooLong`] si une transition posée sur la coupe
    /// qui reste à un clip rogné dure plus que son reste ;
    /// [`Error::Overflow`] si une borne dans la source, ou la durée d'un
    /// reste, sort de l'étendue de [`Timecode`].
    pub(crate) fn plan_lift(&self, rank: usize, range: TimeRange) -> Result<Lifting, Error> {
        let track = &self.tracks[rank];
        let covered = track.covered_by(range)?;
        let kept = track.transitions_kept(&covered)?;
        Ok(Lifting { covered, kept })
    }

    /// Écrit sur la piste de rang `rank` ce que [`Timeline::plan_lift`] a
    /// jugé : chaque clip touché est retiré avec les transitions de ses
    /// coupes, ses restes sont reposés, le second sous un identifiant neuf,
    /// et les transitions des coupes qui restent sont reposées.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants ; le reste a
    /// été jugé avant et ne se produit plus.
    pub(crate) fn apply_lift(&mut self, rank: usize, lifting: Lifting) -> Result<(), Error> {
        let Lifting { mut covered, kept } = lifting;
        let track = self.tracks[rank].id();
        for piece in &mut covered {
            // Deux restes portent l'identifiant du clip : le second en
            // reçoit un neuf, comme la moitié droite d'une scission.
            if let (Some(_), Some(after)) = (&piece.before, &mut piece.after) {
                after.id = self.ids.fresh()?;
            }
        }
        for piece in &covered {
            // Le clip est sur la piste : l'index le connaît, sauf s'il a été
            // écrit hors des opérations.
            self.take_clip(piece.id)
                .ok_or(Error::ClipIndexMismatch { clip: piece.id })?;
            if piece.before.is_none() && piece.after.is_none() {
                self.links.leave(piece.id);
            }
        }
        let rests = covered
            .into_iter()
            .flat_map(|piece| [piece.before, piece.after]);
        for rest in rests.flatten() {
            self.place(track, rest)?;
        }
        for (cut, transition) in kept {
            self.tracks[rank].set_transition(cut, transition)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
