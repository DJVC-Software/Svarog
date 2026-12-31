//! Les pistes que le compilateur lit, et ce qu'il en refuse.

use std::error::Error as StdError;

use svarog_timeline::{Ratio, Timecode, TrackId, fixtures};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Refus, ou « acceptée » pour lire l'un comme l'autre dans une
/// assertion.
fn verdict(timeline: &Timeline) -> String {
    video_tracks(timeline).map_or_else(|error| error.to_string(), |_| "acceptée".to_owned())
}

/// Le premier clip de `timeline`, à zéro.
fn clips_of(timeline: &Timeline) -> Result<Clip, Box<dyn StdError>> {
    Ok(timeline
        .clips_at(Timecode::new(0, 1)?)
        .map(|(_, clip)| clip)
        .next()
        .ok_or("aucun clip à zéro")?
        .clone())
}

fn first_track(timeline: &Timeline) -> Result<TrackId, Box<dyn StdError>> {
    Ok(timeline.tracks().first().ok_or("aucune piste")?.id())
}

/// La piste du fond, la première des pistes vidéo rendues.
fn bottom(timeline: &Timeline) -> Result<&Track, Box<dyn StdError>> {
    Ok(*video_tracks(timeline)?
        .first()
        .ok_or("aucune piste vidéo")?)
}

#[test]
fn the_only_video_track_is_the_one_returned() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let videos = video_tracks(&timeline)?;
    assert_eq!(videos.len(), 1);
    assert_eq!(bottom(&timeline)?.id(), first_track(&timeline)?);
    assert_eq!(bottom(&timeline)?.kind(), TrackKind::Video);
    Ok(())
}

/// Tue : la pile rendue à l'envers, qui poserait le fond sur le
/// dessus, ou une seconde piste vidéo encore refusée.
#[test]
fn a_second_video_track_is_stacked_above_the_first() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    timeline.add_track(TrackKind::Audio, "A1")?;
    let upper = timeline.add_track(TrackKind::Video, "V2")?;
    let ids: Vec<TrackId> = video_tracks(&timeline)?.iter().map(|t| t.id()).collect();
    assert_eq!(ids, [first_track(&timeline)?, upper]);
    Ok(())
}

#[test]
fn an_upper_track_shows_only_where_an_active_clip_plays() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    let pieces: Vec<TimeRange> = timeline.segments()?.iter().map(|s| s.range).collect();
    let upper = timeline.add_track(TrackKind::Video, "V2")?;
    let shown = |timeline: &Timeline| -> Result<bool, Box<dyn StdError>> {
        let track = timeline.track(upper).ok_or("V2 absente")?;
        Ok(shows(track, &pieces))
    };
    assert!(!shown(&timeline)?, "une piste vide ne montre rien");
    let mut clip = clips_of(&timeline)?;
    clip.id = timeline.fresh()?;
    timeline.add_clip(upper, clip)?;
    assert!(shown(&timeline)?);
    timeline.track_mut(upper).ok_or("V2 absente")?.muted = true;
    assert!(!shown(&timeline)?, "une piste muette ne montre rien");
    Ok(())
}

#[test]
fn a_subtitle_track_is_refused_by_kind_even_empty() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    timeline.add_track(TrackKind::Subtitle, "Sous-titres")?;
    assert_eq!(
        verdict(&timeline),
        "le compilateur ne prend pas encore en charge des sous-titres"
    );
    Ok(())
}

#[test]
fn an_audio_track_is_not_a_refusal_and_is_not_the_video_track() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    let voice = timeline.add_track(TrackKind::Audio, "A1")?;
    let track = bottom(&timeline)?;
    assert_eq!(verdict(&timeline), "acceptée");
    assert_eq!(track.id(), first_track(&timeline)?);
    assert_ne!(track.id(), voice);
    Ok(())
}

#[test]
fn a_text_track_is_not_a_refusal_and_is_not_the_video_track() -> TestResult {
    let timeline = fixtures::with_text_layers()?;
    let track = bottom(&timeline)?;
    assert_eq!(verdict(&timeline), "acceptée");
    assert_eq!(track.id(), first_track(&timeline)?);
    assert_eq!(track.kind(), TrackKind::Video);
    Ok(())
}

#[test]
fn a_subtitle_track_is_refused_above_a_second_video_track() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    timeline.add_track(TrackKind::Video, "V2")?;
    timeline.add_track(TrackKind::Subtitle, "Sous-titres")?;
    assert_eq!(
        verdict(&timeline),
        "le compilateur ne prend pas encore en charge des sous-titres"
    );
    Ok(())
}

#[test]
fn a_timeline_without_a_video_track_is_refused() -> TestResult {
    let mut timeline = fixtures::large(0)?;
    let video = first_track(&timeline)?;
    assert!(timeline.remove_track(video).is_some());
    assert_eq!(verdict(&timeline), "aucune piste vidéo dans la timeline");
    assert!(matches!(video_tracks(&timeline), Err(Error::NoVideoTrack)));
    Ok(())
}

/// Le clip que le premier segment offre, ou le refus.
fn first_segment(timeline: &Timeline) -> Result<String, Box<dyn StdError>> {
    let track = bottom(timeline)?;
    let segments = timeline.segments()?;
    let segment = segments.first().ok_or("aucun segment")?;
    Ok(match clip_at(track, segment.range.start()) {
        Some(clip) => format!("clip {:?}", clip.id),
        None => "trou".to_owned(),
    })
}

#[test]
fn the_clip_under_the_segment_start_is_returned_when_active() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    assert_eq!(first_segment(&timeline)?, "clip ClipId(1)");
    Ok(())
}

#[test]
fn a_disabled_clip_and_a_muted_track_are_gaps() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    let video = first_track(&timeline)?;
    let mut first = timeline
        .clips_at(Timecode::new(0, 1)?)
        .map(|(_, clip)| clip.clone())
        .next()
        .ok_or("aucun clip à zéro")?;
    first.enabled = false;
    assert!(timeline.remove_clip(first.id).is_some());
    timeline.add_clip(video, first)?;
    assert_eq!(first_segment(&timeline)?, "trou");
    let mut timeline = fixtures::simple_cut()?;
    timeline.track_mut(video).ok_or("piste absente")?.muted = true;
    assert_eq!(first_segment(&timeline)?, "trou");
    Ok(())
}

#[test]
fn a_clip_at_another_speed_is_offered_like_any_other() -> TestResult {
    // La vitesse est jugée là où elle se traduit (`speed.rs`), pas au
    // choix du clip : ici elle ne change rien.
    let mut timeline = fixtures::simple_cut()?;
    let video = first_track(&timeline)?;
    let mut first = timeline
        .clips_at(Timecode::new(0, 1)?)
        .map(|(_, clip)| clip.clone())
        .next()
        .ok_or("aucun clip à zéro")?;
    first.speed = Ratio::new(2, 1)?;
    assert!(timeline.remove_clip(first.id).is_some());
    timeline.add_clip(video, first)?;
    assert_eq!(first_segment(&timeline)?, "clip ClipId(1)");
    Ok(())
}

#[test]
fn a_transition_is_not_judged_here_and_leaves_both_clips_offered() -> TestResult {
    // Le refus se prononce sur la coupe, pas sur le clip qu'une
    // pièce rencontre (`transitions.rs`) : ici les deux clips de la
    // fixture passent, fondu ou non.
    let timeline = fixtures::with_transition()?;
    let track = bottom(&timeline)?;
    let segments = timeline.segments()?;
    assert_eq!(segments.len(), 2, "le fondu ne découpe pas les segments");
    for segment in &segments {
        assert!(clip_at(track, segment.range.start()).is_some());
    }
    Ok(())
}
