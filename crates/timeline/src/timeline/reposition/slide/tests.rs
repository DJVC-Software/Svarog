//! Les tests du slide : la géométrie des trois clips, les transitions,
//! les refus.

use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timeline::reposition::tests::{
    catalog, clips_of, exhausted, fade, faded, media, span, spans, three, track_mut, track_of,
};
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::track::TrackKind;

use super::*;

type TestResult = Result<(), Error>;

/// Somme des durées timeline des clips de la piste.
fn total(timeline: &Timeline, track: TrackId) -> Result<Timecode, Error> {
    spans(timeline, track)?
        .iter()
        .try_fold(seconds(0)?, |sum, range| sum.checked_add(range.duration()))
}

#[test]
fn slide_moves_the_clip_and_adjusts_both_neighbours_by_delta() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    let catalog = catalog(media);
    timeline.slide(middle.id, seconds(1)?, &catalog)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 3)?, span(3, 6)?, span(6, 8)?],
        "le clip recule d'une seconde, le précédent s'allonge, le suivant raccourcit"
    );
    let clips = clips_of(&timeline, track)?;
    assert_eq!(
        clips[0].source,
        span(1, 4)?,
        "la sortie du précédent avance dans la source"
    );
    assert_eq!(
        clips[1].source, middle.source,
        "la source du clip décalé ne change pas"
    );
    assert_eq!(clips[2].source, span(2, 4)?, "l'entrée du suivant aussi");
    assert_eq!(timeline.duration(), seconds(8)?, "la piste garde sa durée");
    assert_eq!(
        timeline.remove_clip(last.id).map(|clip| clip.position),
        Some(seconds(6)?),
        "l'index a suivi le suivant"
    );
    timeline.add_clip(track, clips[2].clone())?;
    timeline.slide(middle.id, seconds(-1)?, &catalog)?;
    assert_eq!(
        clips_of(&timeline, track)?,
        [first, middle, last],
        "revient"
    );
    timeline.check_invariants()
}

#[test]
fn slide_keeps_the_total_duration_of_the_track_and_moves_the_gaps_with_the_clip() -> TestResult {
    let mut timeline = timeline()?;
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut clips = [
        seconds_at(&mut timeline, 0, 2)?,
        seconds_at(&mut timeline, 3, 2)?,
        seconds_at(&mut timeline, 6, 2)?,
    ];
    let media = media(clips[0].media, 6)?;
    for clip in &mut clips {
        clip.media = media.id;
        clip.source = span(1, 3)?;
        timeline.add_clip(track, clip.clone())?;
    }
    let catalog = catalog(media);
    let was = total(&timeline, track)?;
    // Dix trames en arrière : une demi-seconde n'est pas sur la grille de
    // 25 i/s (SV-266), deux cinquièmes le sont.
    let back = Timecode::new(-2, 5)?;
    timeline.slide(clips[1].id, back, &catalog)?;
    assert_eq!(
        spans(&timeline, track)?,
        [
            TimeRange::between(seconds(0)?, Timecode::new(8, 5)?)?,
            TimeRange::between(Timecode::new(13, 5)?, Timecode::new(23, 5)?)?,
            TimeRange::between(Timecode::new(28, 5)?, seconds(8)?)?,
        ],
        "les trous [8/5, 13/5) et [23/5, 28/5) ont suivi le clip"
    );
    assert_eq!(total(&timeline, track)?, was);
    assert_eq!(timeline.duration(), seconds(8)?);
    timeline.check_invariants()
}

#[test]
fn slide_at_a_fractional_speed_moves_each_source_by_delta_times_its_speed() -> TestResult {
    // Le suivant joue sa source à 5/2 : un cinquième de seconde de piste
    // y vaut une demi-seconde de source, et un cinquième de seconde chez
    // le précédent, à vitesse 1. Un cinquième est cinq trames : c'est la
    // plus petite unité de ce test qui soit sur la grille (SV-266).
    let mut timeline = timeline()?;
    let (track, [first, middle, mut last], media) = three(&mut timeline)?;
    assert_eq!(timeline.remove_clip(last.id), Some(last.clone()));
    last.speed = Ratio::new(5, 2)?;
    last.source = span(1, 4)?;
    timeline.add_clip(track, last.clone())?;
    let catalog = catalog(media);
    let was = total(&timeline, track)?;
    let step = Timecode::new(1, 5)?;
    timeline.slide(middle.id, step, &catalog)?;
    let clips = clips_of(&timeline, track)?;
    assert_eq!(
        clips[0].source,
        TimeRange::between(seconds(1)?, seconds(3)?.checked_add(step)?)?
    );
    assert_eq!(clips[1].position, seconds(2)?.checked_add(step)?);
    assert_eq!(clips[1].source, middle.source);
    assert_eq!(
        clips[2].source,
        TimeRange::between(Timecode::new(3, 2)?, seconds(4)?)?
    );
    assert_eq!(clips[2].position, seconds(5)?.checked_add(step)?);
    assert_eq!(
        clips[2].timeline_range()?.end(),
        last.timeline_range()?.end(),
        "la sortie du suivant ne bouge pas"
    );
    assert_eq!(clips[0].position, first.position);
    assert_eq!(total(&timeline, track)?, was);
    timeline.check_invariants()
}

#[test]
fn slide_carries_the_transitions_of_the_moved_cuts_and_keeps_the_outer_ones() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = faded(&mut timeline)?;
    let catalog = catalog(media);
    let zeroth = seconds_at(&mut timeline, -1, 1)?;
    let fourth = seconds_at(&mut timeline, 8, 1)?;
    timeline.add_clip(track, zeroth)?;
    timeline.add_clip(track, fourth)?;
    let placed = track_mut(&mut timeline, track)?;
    placed.set_transition(seconds(0)?, fade(1, 2)?)?;
    placed.set_transition(seconds(8)?, fade(1, 2)?)?;
    timeline.slide(middle.id, seconds(1)?, &catalog)?;
    let placed = track_of(&timeline, track)?;
    assert_eq!(
        placed.transition_at(seconds(3)?),
        Some(&fade(1, 2)?),
        "l'entrée a suivi"
    );
    assert_eq!(
        placed.transition_at(seconds(6)?),
        Some(&fade(1, 4)?),
        "la sortie aussi"
    );
    assert_eq!(placed.transition_at(seconds(2)?), None);
    assert_eq!(placed.transition_at(seconds(5)?), None);
    assert_eq!(
        placed.transition_at(seconds(0)?),
        Some(&fade(1, 2)?),
        "l'entrée du précédent reste"
    );
    assert_eq!(
        placed.transition_at(seconds(8)?),
        Some(&fade(1, 2)?),
        "la sortie du suivant aussi"
    );
    timeline.check_invariants()
}

#[test]
fn slide_refuses_a_transition_that_no_longer_fits_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = three(&mut timeline)?;
    track_mut(&mut timeline, track)?.set_transition(seconds(5)?, fade(2, 1)?)?;
    let catalog = catalog(media);
    let was = track_of(&timeline, track)?.clone();
    assert_eq!(
        timeline.slide(middle.id, seconds(2)?, &catalog),
        Err(Error::TransitionTooLong {
            at: seconds(5)?,
            max: seconds(1)?,
        }),
        "le suivant ne durerait plus qu'une seconde sous un fondu de deux"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.slide(middle.id, seconds(1)?, &catalog)?;
    assert_eq!(
        track_of(&timeline, track)?.transition_at(seconds(6)?),
        Some(&fade(2, 1)?),
        "à la limite, le fondu tient : le suivant dure exactement deux secondes"
    );
    timeline.check_invariants()
}

#[test]
fn slide_refuses_a_clip_without_a_neighbour_on_either_side() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, _, last], media) = three(&mut timeline)?;
    let catalog = catalog(media);
    let was = track_of(&timeline, track)?.clone();
    let refused = timeline.slide(first.id, seconds(1)?, &catalog);
    assert_eq!(
        refused,
        Err(Error::NoNeighbour {
            clip: first.id,
            edge: Edge::In,
        }),
        "rien avant le premier"
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("clip ClipId(1) : aucun voisin côté In".to_owned())
    );
    assert_eq!(
        timeline.slide(last.id, seconds(-1)?, &catalog),
        Err(Error::NoNeighbour {
            clip: last.id,
            edge: Edge::Out,
        }),
        "rien après le dernier"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn slide_refuses_a_neighbour_that_cannot_extend_or_would_vanish() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    let catalog = catalog(media);
    let was = track_of(&timeline, track)?.clone();
    assert_eq!(
        timeline.slide(middle.id, Timecode::new(-7, 5)?, &catalog),
        Err(exhausted(&last)),
        "le suivant lit dès 1 s : sept cinquièmes plus tôt est avant zéro"
    );
    assert_eq!(
        timeline.slide(middle.id, seconds(4)?, &catalog),
        Err(exhausted(&first)),
        "le précédent lit jusqu'à 3 s dans un média de 6 s : quatre de plus le dépassent"
    );
    assert_eq!(
        timeline.slide(middle.id, seconds(3)?, &catalog),
        Err(Error::EmptyRange {
            duration: seconds(0)?
        }),
        "le suivant, de trois secondes, ne garderait rien"
    );
    assert_eq!(
        timeline.slide(middle.id, seconds(-3)?, &catalog),
        Err(Error::EmptyRange {
            duration: seconds(-1)?
        }),
        "le précédent, de deux secondes, non plus"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn slide_refuses_a_neighbour_whose_media_is_not_in_the_catalog() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, _], media) = three(&mut timeline)?;
    let was = track_of(&timeline, track)?.clone();
    let refused = timeline.slide(middle.id, seconds(1)?, &MediaCatalog::new());
    assert_eq!(
        refused,
        Err(Error::UnknownMedia {
            clip: first.id,
            media: media.id,
        })
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn slide_refuses_a_locked_track_an_unknown_clip_and_changes_nothing_by_zero() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = faded(&mut timeline)?;
    let catalog = catalog(media);
    let was = track_of(&timeline, track)?.clone();
    timeline.slide(middle.id, seconds(0)?, &catalog)?;
    assert_eq!(track_of(&timeline, track)?, &was, "un delta nul");
    let unknown: ClipId = timeline.fresh()?;
    assert_eq!(
        timeline.slide(unknown, seconds(1)?, &catalog),
        Err(Error::UnknownClip { clip: unknown })
    );
    track_mut(&mut timeline, track)?.locked = true;
    assert_eq!(
        timeline.slide(middle.id, seconds(1)?, &catalog),
        Err(Error::TrackLocked { track })
    );
    track_mut(&mut timeline, track)?.locked = false;
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}
