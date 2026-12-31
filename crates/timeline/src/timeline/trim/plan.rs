//! Ce qu'un rognage juge avant d'écrire : le clip rogné, le voisin qu'une
//! borne étendue rencontrerait sans ripple, les transitions des deux
//! coupes du clip qui survivent (`transitions`), et ce que fait ce qui
//! suit avec ripple (`follow`), que la piste juge.
//!
//! Tout se lit sans rien écrire, pour que rien ne soit écrit sur refus.

use crate::clip::Clip;
use crate::error::Error;
use crate::media_ref::MediaRef;
use crate::timecode::Timecode;
use crate::timeline::trim::follow::Follow;
use crate::timeline::trim::transitions::kept_transitions;
use crate::timeline::trim::{Trim, TrimMode};
use crate::track::{Track, stored_range};
use crate::transition::Transition;

/// Ce que le rognage écrira : le clip rogné, les transitions à reposer sur
/// leur coupe une fois le clip posé, et ce que fait ce qui commence à
/// l'ancienne fin du clip ou après, avec ripple.
#[derive(Debug)]
pub(super) struct Plan {
    pub(super) trimmed: Clip,
    pub(super) kept: Vec<(Timecode, Transition)>,
    pub(super) follow: Option<Follow>,
}

/// Juge le rognage de `whole` par `trim` sur sa piste, `media` étant son
/// média, sans rien écrire.
///
/// # Errors
///
/// Ceux de [`Timeline::trim`](crate::Timeline::trim), hors
/// [`Error::UnknownClip`] et [`Error::TrackLocked`], jugés avant.
pub(super) fn plan(
    track: &Track,
    whole: &Clip,
    trim: Trim,
    media: &MediaRef,
) -> Result<Plan, Error> {
    let moved = whole.trimmed(trim.edge, trim.delta, media)?;
    let trimmed = match trim.mode {
        TrimMode::Plain => moved,
        // Avec ripple, c'est ce qui suit qui bouge : le clip garde sa place.
        TrimMode::Ripple => Clip {
            position: whole.position,
            ..moved
        },
    };
    let played = trimmed.timeline_range()?;
    if trim.mode == TrimMode::Plain
        && let Some(with) = track.blocking(played, whole.id)
    {
        return Err(Error::Collision {
            clip: whole.id,
            with,
        });
    }
    let kept = kept_transitions(track, whole, played, trim)?;
    let follow = match trim.mode {
        TrimMode::Plain => None,
        TrimMode::Ripple => Some(Follow::between(stored_range(whole).end(), played.end())?),
    };
    if let Some(follow) = follow {
        follow.check(track)?;
    }
    Ok(Plan {
        trimmed,
        kept,
        follow,
    })
}

#[cfg(test)]
mod tests {
    use crate::error::LayerError;
    use crate::range::TimeRange;
    use crate::ratio::Ratio;
    use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
    use crate::timeline::trim::tests::{
        clips_of, media, span, spans, three, track_mut, track_of, trim,
    };
    use crate::track::TrackKind;
    use crate::track::tests::layer_at;
    use crate::trim::Edge;

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn trim_plain_refuses_a_neighbour_on_the_way_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [first, middle, last], media) = three(&mut timeline)?;
        let refused = timeline.trim(middle.id, trim(Edge::In, -1, TrimMode::Plain)?, &media);
        assert_eq!(
            refused,
            Err(Error::Collision {
                clip: middle.id,
                with: first.id,
            }),
            "l'entrée reculée entrerait dans le premier"
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(3) : le voisin ClipId(1) bloque".to_owned())
        );
        assert_eq!(
            timeline.trim(middle.id, trim(Edge::Out, 1, TrimMode::Plain)?, &media),
            Err(Error::Collision {
                clip: middle.id,
                with: last.id,
            }),
            "la sortie reculée entrerait dans le dernier"
        );
        assert_eq!(
            clips_of(&timeline, track)?,
            [first.clone(), middle.clone(), last],
            "rien n'est écrit"
        );
        timeline.trim(first.id, trim(Edge::Out, -1, TrimMode::Plain)?, &media)?;
        timeline.trim(middle.id, trim(Edge::In, -1, TrimMode::Plain)?, &media)?;
        assert_eq!(
            spans(&timeline, track)?,
            [span(0, 1)?, span(1, 5)?, span(5, 6)?],
            "le trou ouvert par le premier laisse la place"
        );
        timeline.check_invariants()
    }

    #[test]
    fn trim_refuses_a_source_pulled_before_zero_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = three(&mut timeline)?;
        let was = track_of(&timeline, track)?.clone();
        let refused = timeline.trim(middle.id, trim(Edge::In, -2, TrimMode::Ripple)?, &media);
        assert_eq!(
            refused,
            Err(Error::SourceExhausted {
                clip: middle.id,
                media: middle.media
            }),
            "la source commence à 1 s : deux secondes plus tôt est avant zéro"
        );
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.check_invariants()
    }

    #[test]
    fn trim_refuses_a_source_extended_past_the_media_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = three(&mut timeline)?;
        let was = track_of(&timeline, track)?.clone();
        let refused = timeline.trim(middle.id, trim(Edge::Out, 3, TrimMode::Ripple)?, &media);
        assert_eq!(
            refused,
            Err(Error::SourceExhausted {
                clip: middle.id,
                media: middle.media
            }),
            "la source finit à 4 s dans un média de 6 s : trois secondes de plus le dépassent"
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(3) : la source sort du média MediaId(2)".to_owned())
        );
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.check_invariants()
    }

    #[test]
    fn trim_refuses_an_emptied_clip_and_writes_nothing() -> TestResult {
        let mut timeline = timeline()?;
        let (track, [_, middle, _], media) = three(&mut timeline)?;
        let was = track_of(&timeline, track)?.clone();
        assert_eq!(
            timeline.trim(middle.id, trim(Edge::In, 3, TrimMode::Plain)?, &media),
            Err(Error::EmptyRange {
                duration: seconds(0)?
            }),
            "l'entrée rejoint la sortie"
        );
        assert_eq!(
            timeline.trim(middle.id, trim(Edge::Out, -4, TrimMode::Ripple)?, &media),
            Err(Error::EmptyRange {
                duration: seconds(-1)?
            }),
            "la sortie dépasse l'entrée"
        );
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.check_invariants()
    }

    #[test]
    fn trim_at_a_fractional_speed_moves_the_source_by_delta_times_speed() -> TestResult {
        // Deux secondes de source à 5/2 posées en 2 s — vingt trames de
        // piste : un cinquième de seconde de piste vaut exactement une
        // demi-seconde de source. L'écart est sur la trame, comme la règle
        // l'exige de tout écart qui déplace une borne (SV-266).
        let mut timeline = timeline()?;
        let (track, mut fast) = placed(&mut timeline, 2, 2)?;
        assert_eq!(timeline.remove_clip(fast.id), Some(fast.clone()));
        fast.speed = Ratio::new(5, 2)?;
        timeline.add_clip(track, fast.clone())?;
        let media = media(fast.media, 3)?;
        let step = Timecode::new(1, 5)?;
        let out = Trim {
            edge: Edge::Out,
            delta: step,
            mode: TrimMode::Ripple,
        };
        timeline.trim(fast.id, out, &media)?;
        let clip = &clips_of(&timeline, track)?[0];
        assert_eq!(
            clip.source,
            TimeRange::new(seconds(0)?, Timecode::new(5, 2)?)?
        );
        assert_eq!(clip.position, seconds(2)?);
        assert_eq!(
            clip.timeline_range()?.end(),
            fast.timeline_range()?.end().checked_add(step)?
        );
        let r#in = Trim {
            edge: Edge::In,
            delta: step,
            mode: TrimMode::Plain,
        };
        timeline.trim(fast.id, r#in, &media)?;
        let clip = &clips_of(&timeline, track)?[0];
        assert_eq!(
            clip.source,
            TimeRange::between(Timecode::new(1, 2)?, Timecode::new(5, 2)?)?
        );
        assert_eq!(clip.position, seconds(2)?.checked_add(step)?);
        assert_eq!(clip.speed, fast.speed, "la vitesse ne change pas");
        timeline.check_invariants()
    }

    #[test]
    fn trim_ripple_moves_the_layers_of_a_text_track_and_refuses_one_that_would_catch_up()
    -> TestResult {
        let mut timeline = timeline()?;
        let track = timeline.add_track(TrackKind::Text, "T")?;
        let first = seconds_at(&mut timeline, 0, 2)?;
        let mut second = seconds_at(&mut timeline, 2, 1)?;
        second.media = first.media;
        let media = media(first.media, 6)?;
        timeline.add_clip(track, first.clone())?;
        timeline.add_clip(track, second.clone())?;
        for (at, seconds) in [(0, 2), (3, 1)] {
            let layer = layer_at(&mut timeline.ids, at, seconds)?;
            track_mut(&mut timeline, track)?.add_layer(layer)?;
        }
        timeline.trim(first.id, trim(Edge::Out, -1, TrimMode::Ripple)?, &media)?;
        let layers: Vec<TimeRange> = track_of(&timeline, track)?
            .layers()
            .map(|layer| layer.range)
            .collect();
        assert_eq!(
            layers,
            [span(0, 2)?, span(2, 3)?],
            "le calque qui commençait à l'ancienne fin ou après avance, l'autre reste"
        );
        assert_eq!(spans(&timeline, track)?, [span(0, 1)?, span(1, 2)?]);
        let was = track_of(&timeline, track)?.clone();
        let forward = Trim {
            edge: Edge::In,
            delta: Timecode::new(2, 5)?,
            mode: TrimMode::Ripple,
        };
        assert!(
            matches!(
                timeline.trim(second.id, forward, &media),
                Err(Error::Layer(LayerError::LayerOverlap { .. }))
            ),
            "[2, 3) avancé de deux cinquièmes entrerait dans [0, 2)"
        );
        assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
        timeline.check_invariants()
    }
}
