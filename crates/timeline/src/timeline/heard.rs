//! Ce qu'on entend au mélange (SV-413) : les pistes qui sonnent, moins les
//! muettes, et seulement celles en solo dès qu'une piste qui sonne l'est.
//!
//! Le solo ne compte que sur une piste qui porte du son : une piste de
//! titres « en solo » ne doit pas faire taire le montage entier. Une piste
//! muette reste muette en solo, comme dans Premiere : couper un son ne
//! demande pas de défaire un solo.
//!
//! Une piste guide (SV-485) s'entend comme les autres, solo compris : seul
//! le rendu la laisse de côté ([`Timeline::exported`]).

use crate::timeline::Timeline;
use crate::track::{Track, TrackKind};

impl Timeline {
    /// Vrai si le son de `track` entre au mélange : elle porte du son, elle
    /// n'est pas muette, et aucune piste qui sonne n'est en solo, ou elle
    /// l'est.
    #[must_use]
    pub fn heard(&self, track: &Track) -> bool {
        if !sounds(track) || track.muted {
            return false;
        }
        track.solo
            || !self
                .tracks()
                .iter()
                .any(|other| sounds(other) && other.solo)
    }

    /// Vrai si le son de `track` part au rendu (SV-485) : on l'entend, et
    /// ce n'est pas une piste guide. Le guide s'entend en lecture et
    /// n'entre ni à l'export, ni aux pistes séparées, ni à la mesure du
    /// master, ni aux contrôles du mix exporté.
    #[must_use]
    pub fn exported(&self, track: &Track) -> bool {
        self.heard(track) && !track.guide
    }
}

/// Vrai si `track` est d'une nature qui porte du son.
const fn sounds(track: &Track) -> bool {
    matches!(track.kind(), TrackKind::Video | TrackKind::Audio)
}

#[cfg(test)]
mod tests {
    use crate::error::Error;
    use crate::ids::TrackId;
    use crate::timeline::tests::settings;

    use super::*;

    /// Une voix, une musique, des titres.
    fn mix() -> Result<(Timeline, [TrackId; 3]), Error> {
        let mut timeline = Timeline::new(settings()?);
        let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
        let music = timeline.add_track(TrackKind::Audio, "Musique")?;
        let titles = timeline.add_track(TrackKind::Text, "Titres")?;
        Ok((timeline, [voice, music, titles]))
    }

    fn heard(timeline: &Timeline, id: TrackId) -> bool {
        timeline
            .track(id)
            .is_some_and(|track| timeline.heard(track))
    }

    #[test]
    fn without_solo_every_sounding_track_that_is_not_muted_is_heard() -> Result<(), Error> {
        let (mut timeline, [voice, music, titles]) = mix()?;
        assert!(heard(&timeline, voice) && heard(&timeline, music));
        assert!(!heard(&timeline, titles), "des titres ne sonnent pas");
        timeline
            .track_mut(music)
            .ok_or(Error::ZeroDenominator)?
            .muted = true;
        assert!(!heard(&timeline, music));
        Ok(())
    }

    #[test]
    fn a_solo_silences_every_other_sounding_track() -> Result<(), Error> {
        let (mut timeline, [voice, music, _]) = mix()?;
        timeline
            .track_mut(voice)
            .ok_or(Error::ZeroDenominator)?
            .solo = true;
        assert!(heard(&timeline, voice));
        assert!(!heard(&timeline, music));
        Ok(())
    }

    #[test]
    fn a_muted_track_stays_silent_in_solo() -> Result<(), Error> {
        let (mut timeline, [voice, music, _]) = mix()?;
        let track = timeline.track_mut(voice).ok_or(Error::ZeroDenominator)?;
        track.solo = true;
        track.muted = true;
        assert!(!heard(&timeline, voice));
        assert!(!heard(&timeline, music), "le solo tient encore");
        Ok(())
    }

    #[test]
    fn a_solo_on_a_track_without_sound_silences_nothing() -> Result<(), Error> {
        let (mut timeline, [voice, music, titles]) = mix()?;
        timeline
            .track_mut(titles)
            .ok_or(Error::ZeroDenominator)?
            .solo = true;
        assert!(heard(&timeline, voice) && heard(&timeline, music));
        Ok(())
    }

    #[test]
    fn a_guide_track_is_heard_but_never_exported() -> Result<(), Error> {
        let (mut timeline, [voice, music, _]) = mix()?;
        timeline
            .track_mut(music)
            .ok_or(Error::ZeroDenominator)?
            .guide = true;
        let read = |id| timeline.track(id).ok_or(Error::ZeroDenominator);
        assert!(timeline.heard(read(music)?), "on l'entend en lecture");
        assert!(
            !timeline.exported(read(music)?),
            "elle ne part pas au rendu"
        );
        assert!(timeline.exported(read(voice)?));
        Ok(())
    }
}
