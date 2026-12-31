//! La piste lue telle qu'écrite, sans ses règles : ce qu'un rapport
//! ([`Track::violations`](crate::Track), `validate`) nomme au lieu de le
//! refuser.
//!
//! `serialize` relit une piste par ses écritures, qui refusent la première
//! faute. Ici, la forme écrite est posée telle quelle, et seul ce que la
//! structure ne peut pas porter — et que `validate` ne dirait donc jamais —
//! reste refusé : la timeline lue sans règles (`Unvalidated`) passe par
//! ici, puis `validate` dit tout le reste.

use crate::error::{Error, LayerError};
use crate::text_layer::TextLayer;
use crate::track::serialize::Stored;
use crate::track::{Track, TrackKind};

impl Track {
    /// La piste telle qu'écrite, sans les règles que `validate` rapporte :
    /// clips, transitions et calques sont posés tels quels, chevauchés,
    /// hors coupe ou trop longs. Reste refusé ce que la structure ne peut
    /// pas porter, que `validate` ne dirait donc jamais : un clip sans
    /// intervalle sur la piste, deux clips ou deux calques au même instant
    /// de début, une transition sans durée, un calque sur une piste d'une
    /// autre nature.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroSpeed`] ou [`Error::Overflow`] pour un clip sans
    /// intervalle ; [`Error::Overlap`] pour deux clips au même instant de
    /// début ; [`Error::EmptyRange`] pour une transition sans durée ;
    /// [`Error::WrongTrackKind`] pour un calque hors d'une piste `Text` ;
    /// [`LayerError::LayerOverlap`] pour deux calques au même instant de début.
    pub(crate) fn unvalidated(stored: Stored) -> Result<Self, Error> {
        let mut track = Self::new(stored.id, stored.kind, stored.name);
        track.muted = stored.muted;
        track.locked = stored.locked;
        track.volume = stored.volume;
        track.solo = stored.solo;
        track.pan = stored.pan;
        track.duck = stored.duck;
        track.guide = stored.guide;
        for clip in stored.clips {
            let start = clip.timeline_range()?.start();
            let id = clip.id;
            if let Some(twin) = track.clips.insert(start, clip) {
                return Err(Error::Overlap {
                    track: track.id,
                    a: twin.id,
                    b: id,
                });
            }
        }
        for (at, transition) in stored.transitions {
            if transition.duration.num() <= 0 {
                return Err(Error::EmptyRange {
                    duration: transition.duration,
                });
            }
            track.transitions.insert(at, transition);
        }
        track.place_layers_unvalidated(stored.layers)?;
        Ok(track)
    }

    fn place_layers_unvalidated(&mut self, layers: Vec<TextLayer>) -> Result<(), Error> {
        if self.kind != TrackKind::Text && !layers.is_empty() {
            return Err(Error::WrongTrackKind {
                track: self.id,
                kind: self.kind,
                expected: TrackKind::Text,
            });
        }
        for layer in layers {
            let id = layer.id;
            if let Some(twin) = self.layers.insert(layer.range.start(), layer) {
                return Err(LayerError::LayerOverlap {
                    track: self.id,
                    a: twin.id,
                    b: id,
                }
                .into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::IdGen;
    use crate::timecode::Timecode;
    use crate::track::serialize::tests::two_clips_and_a_fade;
    use crate::track::tests::layer_at;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// La piste lue sans ses règles, ou le message de ce qu'elle refuse
    /// encore.
    fn unvalidated(json: &str) -> Result<Track, String> {
        let stored: Stored = serde_json::from_str(json).map_err(|error| error.to_string())?;
        Track::unvalidated(stored).map_err(|error| error.to_string())
    }

    #[test]
    fn unvalidated_keeps_an_overlap_and_a_transition_off_its_cut_for_the_report() -> TestResult {
        let mut ids = IdGen::new();
        let json = two_clips_and_a_fade(&mut ids)?;
        let overlapping = json.replace(r#""position":"1/1""#, r#""position":"1/2""#);
        let track = unvalidated(&overlapping)?;
        assert_eq!(track.clips().len(), 2, "les deux clips sont posés");
        assert_eq!(
            track
                .transition_at(Timecode::new(1, 1)?)
                .map(|fade| fade.duration),
            Some(Timecode::new(1, 2)?),
            "la transition aussi, sans coupe sous elle"
        );
        assert!(track.check_invariants().is_err());
        let strict: Result<Track, _> = serde_json::from_str(&overlapping);
        assert!(strict.is_err(), "la lecture avec règles refuse toujours");
        Ok(())
    }

    #[test]
    fn unvalidated_still_refuses_what_the_structure_cannot_hold() -> TestResult {
        let mut ids = IdGen::new();
        let json = two_clips_and_a_fade(&mut ids)?;
        let same_start = json.replace(r#""position":"1/1""#, r#""position":"0/1""#);
        assert_eq!(
            unvalidated(&same_start),
            Err("piste TrackId(0) : les clips ClipId(1) et ClipId(3) se chevauchent".to_owned()),
            "deux clips au même instant de début"
        );
        let frozen = json.replace(
            r#""speed":"1/1","enabled":true},{"#,
            r#""speed":"0/1","enabled":true},{"#,
        );
        assert_eq!(unvalidated(&frozen), Err("vitesse nulle".to_owned()));
        let empty = json.replace(r#""duration":"1/2"}}"#, r#""duration":"0/1"}}"#);
        assert_eq!(
            unvalidated(&empty),
            Err("intervalle vide : durée 0/1 s".to_owned())
        );
        let layered = json.replace(
            r#""layers":[]"#,
            &format!(
                r#""layers":[{}]"#,
                serde_json::to_string(&layer_at(&mut ids, 0, 1)?)?
            ),
        );
        assert_eq!(
            unvalidated(&layered),
            Err("piste TrackId(0) de nature Video : Text attendue".to_owned())
        );
        Ok(())
    }
}
