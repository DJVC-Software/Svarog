use crate::error::GridError;
use crate::frame_rate::FrameRate;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::tests::{text_layer, timeline};
use crate::track::TrackKind;
use crate::track::tests::layer_at;

use super::*;

type TestResult = Result<(), Error>;

#[test]
fn add_layer_places_the_layer_on_the_named_track() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let layer = text_layer(&mut timeline, (0, 1), (2, 1))?;
    timeline.add_layer(text, layer.clone())?;
    assert_eq!(
        timeline.track(text).map(|track| track.layers().count()),
        Some(1)
    );
    timeline.check_invariants()
}

#[test]
fn add_layer_refuses_an_unknown_track() -> TestResult {
    let mut timeline = timeline()?;
    let unknown: TrackId = timeline.fresh()?;
    let layer = text_layer(&mut timeline, (0, 1), (2, 1))?;
    assert_eq!(
        timeline.add_layer(unknown, layer),
        Err(Error::UnknownTrack { track: unknown })
    );
    Ok(())
}

#[test]
fn add_layer_refuses_a_range_off_the_frame_on_either_bound() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let start = text_layer(&mut timeline, (1, 3), (2, 1))?;
    assert_eq!(
        timeline.add_layer(text, start),
        Err(GridError::OffFrame {
            at: Timecode::new(1, 3)?,
            frame: Timecode::new(8, 25)?,
            rate: FrameRate::FPS_25,
        }
        .into())
    );
    // Début sur la trame, fin entre deux : 1/25 + 1/2 = 27/50 s.
    let end = text_layer(&mut timeline, (1, 25), (1, 2))?;
    assert_eq!(
        timeline.add_layer(text, end),
        Err(GridError::OffFrame {
            at: Timecode::new(27, 50)?,
            frame: Timecode::new(13, 25)?,
            rate: FrameRate::FPS_25,
        }
        .into())
    );
    assert_eq!(
        timeline.track(text).map(|track| track.layers().count()),
        Some(0),
        "rien n'est écrit sur refus"
    );
    timeline.check_invariants()
}

#[test]
fn a_negative_start_on_the_frame_is_still_accepted() -> TestResult {
    // SV-081 s'appuie sur un calque qui commence avant zéro : son
    // chemin « pas de fenêtre » est `None` et non `Some([0, durée))`
    // pour cette seule raison. Ce ticket ne ferme pas ce trou.
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let early = text_layer(&mut timeline, (-3, 25), (2, 1))?;
    let id: LayerId = early.id;
    timeline.add_layer(text, early)?;
    assert_eq!(
        timeline
            .track(text)
            .and_then(|track| track.layers().next().map(|layer| layer.id)),
        Some(id)
    );
    timeline.check_invariants()
}

#[test]
fn layer_finds_a_layer_and_its_track_across_the_stack() -> TestResult {
    let mut timeline = timeline()?;
    let mut placed = Vec::new();
    for name in ["T1", "T2"] {
        let track = timeline.add_track(TrackKind::Text, name)?;
        let layer = layer_at(timeline.ids_mut(), 1, 2)?;
        placed.push((track, layer.id));
        timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?
            .add_layer(layer)?;
    }
    for (track, id) in placed {
        let found = timeline.layer(id);
        assert_eq!(found.map(|(on, _)| on.id()), Some(track));
        assert_eq!(found.map(|(_, layer)| layer.id), Some(id));
        assert_eq!(
            found.map(|(_, layer)| layer.range.start()),
            Some(Timecode::new(1, 1)?)
        );
    }
    let unknown: LayerId = timeline.fresh()?;
    assert!(timeline.layer(unknown).is_none());
    Ok(())
}

#[test]
fn layer_names_the_twin_that_validate_does_not() -> TestResult {
    let mut timeline = timeline()?;
    let low = timeline.add_track(TrackKind::Text, "bas")?;
    let high = timeline.add_track(TrackKind::Text, "haut")?;
    let layer = layer_at(timeline.ids_mut(), 0, 1)?;
    let mut twin = layer.clone();
    twin.range = layer_at(timeline.ids_mut(), 5, 1)?.range;
    // Le jumeau d'abord, sur la piste du dessus : l'ordre de pose ne
    // compte pas, l'ordre d'empilement si.
    for (track, layer) in [(high, twin), (low, layer)] {
        timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?
            .add_layer(layer)?;
    }
    let id = timeline.tracks()[0].layers().map(|layer| layer.id).next();
    let found = id.and_then(|id| timeline.layer(id));
    assert_eq!(found.map(|(on, _)| on.id()), Some(low));
    let reported = timeline.validate();
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert_eq!(reported[0].track, Some(high));
    Ok(())
}

/// Une piste de titres et un calque posé en `[0, 2)`, sur la trame.
fn titled(timeline: &mut Timeline) -> Result<(TrackId, TextLayer), Error> {
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let placed = text_layer(timeline, (0, 1), (2, 1))?;
    timeline.add_layer(text, placed.clone())?;
    Ok((text, placed))
}

/// `layer` déplacé sur `[start, start + duration)`, en fractions de seconde.
fn moved(layer: &TextLayer, start: (i64, u32), duration: (i64, u32)) -> Result<TextLayer, Error> {
    let mut moved = layer.clone();
    moved.range = TimeRange::new(
        Timecode::new(start.0, start.1)?,
        Timecode::new(duration.0, duration.1)?,
    )?;
    Ok(moved)
}

/// Le refus que `at` reçoit à 25 i/s, `frame` étant la trame qui le contient.
fn off_frame(at: (i64, u32), frame: i64) -> Result<Error, Error> {
    Ok(GridError::OffFrame {
        at: Timecode::new(at.0, at.1)?,
        frame: Timecode::new(frame, 25)?,
        rate: FrameRate::FPS_25,
    }
    .into())
}

#[test]
fn replace_layer_refuses_a_range_moved_off_the_frame_on_either_bound() -> TestResult {
    let mut timeline = timeline()?;
    let (_, placed) = titled(&mut timeline)?;
    let start = moved(&placed, (1, 3), (2, 1))?;
    assert_eq!(timeline.replace_layer(start), Err(off_frame((1, 3), 8)?));
    // Début sur la trame, fin entre deux : 1/25 + 1/2 = 27/50 s.
    let end = moved(&placed, (1, 25), (1, 2))?;
    assert_eq!(timeline.replace_layer(end), Err(off_frame((27, 50), 13)?));
    assert_eq!(
        timeline.layer(placed.id).map(|(_, layer)| layer),
        Some(&placed),
        "rien n'est écrit sur refus"
    );
    timeline.check_invariants()
}

#[test]
fn replace_layer_moves_a_layer_on_the_frame_and_refuses_an_unknown_one() -> TestResult {
    let mut timeline = timeline()?;
    let (text, placed) = titled(&mut timeline)?;
    let mut stranger = placed.clone();
    stranger.id = timeline.fresh()?;
    assert_eq!(
        timeline.replace_layer(stranger.clone()),
        Err(LayerError::UnknownLayer { layer: stranger.id }.into())
    );
    let later = moved(&placed, (13, 25), (1, 1))?;
    timeline.replace_layer(later.clone())?;
    assert_eq!(
        timeline
            .layer(placed.id)
            .map(|(on, layer)| (on.id(), layer)),
        Some((text, &later))
    );
    timeline.check_invariants()
}

#[test]
fn replace_layer_keeps_a_range_off_the_frame_that_it_does_not_move() -> TestResult {
    // Un projet écrit avant SV-266 se relit hors trame : en changer le
    // texte passe, le déplacer exige la trame.
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "T1")?;
    let legacy = text_layer(&mut timeline, (1, 3), (2, 1))?;
    timeline
        .track_mut(text)
        .ok_or(Error::UnknownTrack { track: text })?
        .add_layer(legacy.clone())?;
    let mut retitled = legacy.clone();
    retitled.set_content("Titre revu")?;
    timeline.replace_layer(retitled.clone())?;
    assert_eq!(
        timeline.layer(legacy.id).map(|(_, layer)| layer),
        Some(&retitled)
    );
    let elsewhere = moved(&retitled, (2, 3), (2, 1))?;
    assert_eq!(
        timeline.replace_layer(elsewhere),
        Err(off_frame((2, 3), 16)?)
    );
    Ok(())
}
