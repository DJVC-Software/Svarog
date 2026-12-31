//! Les transitions des deux coupes d'un clip qui survivent à son rognage,
//! à reposer sur leur coupe une fois le clip rogné posé.
//!
//! Une coupe qui disparaît emporte sa transition, comme au retrait d'un
//! clip : sans ripple, la borne déplacée n'est plus une coupe. Une coupe
//! qui reste — l'autre borne — ou qui suit ce qui recule — la fin, avec
//! ripple, réindexée à la nouvelle fin — garde la sienne si elle tient
//! encore dans le clip rogné, la règle de [`Track::set_transition`]
//! ([`Track::transition_kept`]) ; sinon refus, elle n'est ni raccourcie ni
//! retirée en silence, comme pour `split`.

use crate::clip::Clip;
use crate::error::Error;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::trim::{Trim, TrimMode};
use crate::track::{Track, stored_range};
use crate::transition::Transition;
use crate::trim::Edge;

/// Les transitions des deux coupes de `whole` qui survivent, sur leur
/// coupe d'après le rognage, `played` étant l'intervalle du clip rogné.
///
/// # Errors
///
/// [`Error::TransitionTooLong`] nommant la coupe d'origine et la durée du
/// clip rogné, qui ne la tient plus.
pub(super) fn kept_transitions(
    track: &Track,
    whole: &Clip,
    played: TimeRange,
    trim: Trim,
) -> Result<Vec<(Timecode, Transition)>, Error> {
    let max = played.duration();
    let mut kept = Vec::with_capacity(2);
    if (trim.edge, trim.mode) != (Edge::In, TrimMode::Plain) {
        kept.extend(track.transition_kept(whole.position, max)?);
    }
    if (trim.edge, trim.mode) != (Edge::Out, TrimMode::Plain) {
        let end = track.transition_kept(stored_range(whole).end(), max)?;
        kept.extend(end.map(|(_, transition)| (played.end(), transition)));
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use crate::ids::TrackId;
    use crate::media_ref::MediaRef;
    use crate::timeline::Timeline;
    use crate::timeline::tests::{seconds, timeline};
    use crate::timeline::trim::tests::{span, spans, three, track_mut, track_of, trim};
    use crate::transition::TransitionKind;

    use super::*;

    type TestResult = Result<(), Error>;

    fn fade(num: i64, den: u32) -> Result<Transition, Error> {
        Ok(Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        })
    }

    /// Les trois clips, un fondu d'une demi-seconde sur la coupe en 2 s
    /// et d'un quart sur celle en 5 s.
    fn faded(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3], MediaRef), Error> {
        let (track, clips, media) = three(timeline)?;
        let placed = track_mut(timeline, track)?;
        placed.set_transition(seconds(2)?, fade(1, 2)?)?;
        placed.set_transition(seconds(5)?, fade(1, 4)?)?;
        Ok((track, clips, media))
    }

    #[test]
    fn trim_keeps_the_transition_of_the_cut_that_stays() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = faded(&mut timeline)?;
        timeline.trim(middle.id, trim(Edge::Out, -1, TrimMode::Plain)?, &media)?;
        assert_eq!(
            track_of(&timeline, track)?.transition_at(seconds(2)?),
            Some(&fade(1, 2)?),
            "l'entrée n'a pas bougé : sa coupe et son fondu restent"
        );
        timeline.trim(middle.id, trim(Edge::In, 1, TrimMode::Ripple)?, &media)?;
        assert_eq!(
            track_of(&timeline, track)?.transition_at(seconds(2)?),
            Some(&fade(1, 2)?),
            "avec ripple, l'entrée reste à sa place : sa coupe aussi"
        );
        timeline.check_invariants()
    }

    #[test]
    fn trim_ripple_carries_the_end_transition_with_the_cut_that_moves() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = faded(&mut timeline)?;
        timeline.trim(middle.id, trim(Edge::Out, -1, TrimMode::Ripple)?, &media)?;
        let placed = track_of(&timeline, track)?;
        assert_eq!(
            placed.transition_at(seconds(4)?),
            Some(&fade(1, 4)?),
            "la coupe de fin a avancé avec ce qui suit, son fondu aussi"
        );
        assert_eq!(placed.transition_at(seconds(5)?), None);
        assert_eq!(
            spans(&timeline, track)?,
            [span(0, 2)?, span(2, 4)?, span(4, 5)?]
        );
        timeline.check_invariants()
    }

    #[test]
    fn trim_plain_drops_the_transition_of_the_cut_that_vanishes() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = faded(&mut timeline)?;
        timeline.trim(middle.id, trim(Edge::In, 1, TrimMode::Plain)?, &media)?;
        let placed = track_of(&timeline, track)?;
        assert_eq!(
            placed.transition_at(seconds(2)?),
            None,
            "la coupe d'entrée n'existe plus : un trou l'a remplacée"
        );
        assert_eq!(
            placed.transition_at(seconds(3)?),
            None,
            "et rien ne la suit"
        );
        assert_eq!(
            placed.transition_at(seconds(5)?),
            Some(&fade(1, 4)?),
            "l'autre coupe reste"
        );
        assert_eq!(
            spans(&timeline, track)?,
            [span(0, 2)?, span(3, 5)?, span(5, 6)?]
        );
        timeline.check_invariants()
    }

    #[test]
    fn trim_that_would_leave_a_transition_longer_than_the_clip_is_refused() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = three(&mut timeline)?;
        track_mut(&mut timeline, track)?.set_transition(seconds(5)?, fade(1, 1)?)?;
        let was = track_of(&timeline, track)?.clone();
        let short = Trim {
            edge: Edge::In,
            delta: Timecode::new(13, 5)?,
            mode: TrimMode::Ripple,
        };
        let refused = timeline.trim(middle.id, short, &media);
        assert_eq!(
            refused,
            Err(Error::TransitionTooLong {
                at: seconds(5)?,
                max: Timecode::new(2, 5)?,
            }),
            "le clip ne durerait plus que deux cinquièmes sous un fondu d'une seconde"
        );
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.trim(middle.id, trim(Edge::In, 2, TrimMode::Ripple)?, &media)?;
        assert_eq!(
            track_of(&timeline, track)?.transition_at(seconds(3)?),
            Some(&fade(1, 1)?),
            "à la limite, le fondu tient : le clip dure exactement une seconde"
        );
        timeline.check_invariants()
    }
}
