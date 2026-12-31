//! Écraser : poser un clip sur une piste à la place de ce qu'il recouvre,
//! sans rien déplacer.
//!
//! C'est un retrait suivi d'une pose : l'intervalle du clip posé est
//! retiré de la piste comme par [`Timeline::lift`] — rien ne reste d'un
//! clip entièrement recouvert, un reste rogné du côté recouvert, deux
//! restes si le clip contenait l'intervalle, les transitions des coupes
//! qui restent reposées, celles des coupes qui disparaissent parties avec
//! elles (`remove/lift.rs`) —, puis le clip est posé par les écritures de
//! `clips`, qui tiennent l'index par identifiant. Tout est jugé avant la
//! première écriture.

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;

#[cfg(test)]
mod oracle;

impl Timeline {
    /// Pose `clip` en `at` sur la piste `track`, quelle que soit sa
    /// `position`, à la place de ce qui s'y trouvait, et rend son
    /// identifiant.
    ///
    /// Un clip entièrement recouvert est retiré ; un clip recouvert d'un
    /// côté est rogné de ce côté, sa source rognée de la durée recouverte
    /// fois sa vitesse, en rationnel exact ; un clip qui contient
    /// l'intervalle posé est scindé en deux restes, le second sous un
    /// identifiant neuf. Rien d'autre ne bouge : la durée de la timeline ne
    /// change que si le clip posé finit après elle. Une transition sur une
    /// coupe qui disparaît est retirée ; une transition sur la coupe qui
    /// reste à un clip rogné y reste.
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
    /// // Six secondes posées à zéro, puis deux secondes écrasées à 2 s.
    /// let zero = Timecode::new(0, 1)?;
    /// let six = TimeRange::new(zero, Timecode::new(6, 1)?)?;
    /// let two = TimeRange::new(zero, Timecode::new(2, 1)?)?;
    /// let talk = Clip::new(timeline.fresh()?, &media, six, zero)?;
    /// let b_roll = Clip::new(timeline.fresh()?, &media, two, zero)?;
    /// timeline.add_clip(video, talk.clone())?;
    /// let posed = timeline.overwrite(video, Timecode::new(2, 1)?, b_roll.clone())?;
    /// assert_eq!(posed, b_roll.id);
    /// // Rien ne recule : la durée ne change pas, et le clip écrasé est
    /// // scindé en deux restes, le second sous un identifiant neuf.
    /// assert_eq!(timeline.duration(), Timecode::new(6, 1)?);
    /// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
    /// assert_eq!(track.clip_at(zero).map(|clip| clip.id), Some(talk.id));
    /// assert_eq!(track.clip_at(Timecode::new(3, 1)?).map(|clip| clip.id), Some(b_roll.id));
    /// let at = Timecode::new(4, 1)?;
    /// let rest = track.clip_at(at).ok_or(Error::NoClipAt { track: video, at })?;
    /// assert_ne!(rest.id, talk.id);
    /// // Le reste joue la suite de la source : les secondes 4 à 6 du média.
    /// assert_eq!(rest.source, TimeRange::new(at, Timecode::new(2, 1)?)?);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si la piste est verrouillée ;
    /// [`Error::DuplicateClip`] si un clip de la timeline porte déjà
    /// l'identifiant de `clip` ; [`Error::ZeroSpeed`] ou
    /// [`Error::Overflow`] si `clip` posé en `at`, ou un reste, n'a pas
    /// d'intervalle sur la piste ; [`Error::TransitionTooLong`] si une
    /// transition posée sur la coupe qui reste à un clip rogné dure plus
    /// que son reste : elle n'est ni raccourcie ni retirée en silence ;
    /// [`Error::FadesTooLong`] si les fondus de `clip` n'y tiennent pas ;
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants. Rien n'est
    /// écrit sur refus.
    pub fn overwrite(&mut self, track: TrackId, at: Timecode, clip: Clip) -> Result<ClipId, Error> {
        self.on_grid(at)?;
        self.on_grid(clip.timeline_range()?.duration())?;
        let rank = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        if self.tracks[rank].locked {
            return Err(Error::TrackLocked { track });
        }
        if self.index.contains(clip.id) {
            return Err(Error::DuplicateClip { id: clip.id });
        }
        let placed = Clip {
            position: at,
            ..clip
        };
        // Avant de rogner les voisins : `place` jugerait les fondus après
        // (SV-441).
        placed.check_fades()?;
        let lifting = self.plan_lift(rank, placed.timeline_range()?)?;
        self.apply_lift(rank, lifting)?;
        let id = placed.id;
        self.place(track, placed)?;
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(id)
    }
}

// Les aides sont `pub(super)` : l'oracle écrase la même piste.
#[cfg(test)]
mod tests;
