//! Ce que chaque fixture promet : sa durée, sa forme piste par piste, et
//! les instants que le rendu et l'export iront y lire.

use std::time::{Duration, Instant};

use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::track::Track;

use super::*;

type TestResult = Result<(), Error>;

/// Nature, nom, nombre de clips et de calques de chaque piste, dans
/// l'ordre d'empilement.
fn shape(timeline: &Timeline) -> Vec<(TrackKind, &str, usize, usize)> {
    timeline
        .tracks()
        .iter()
        .map(|track| {
            let layers = track.layers().count();
            (
                track.kind(),
                track.name.as_str(),
                track.clips().len(),
                layers,
            )
        })
        .collect()
}

fn track_at(timeline: &Timeline, rank: usize) -> &Track {
    &timeline.tracks()[rank]
}

#[test]
fn simple_cut_tiles_two_clips_on_one_video_track_without_a_gap() -> TestResult {
    let timeline = simple_cut()?;
    assert_eq!(timeline.duration(), seconds(5)?);
    assert_eq!(shape(&timeline), [(TrackKind::Video, "V1", 2, 0)]);
    let video = track_at(&timeline, 0);
    assert_eq!(timeline.gaps(video.id())?, []);
    assert_eq!(
        timeline.clips_at(seconds(2)?).count(),
        1,
        "la coupe est un instant du second clip"
    );
    assert!(video.transition_at(seconds(2)?).is_none());
    Ok(())
}

#[test]
fn with_transition_is_the_simple_cut_plus_a_half_second_cross_fade() -> TestResult {
    let timeline = with_transition()?;
    assert_eq!(timeline.duration(), seconds(5)?);
    assert_eq!(shape(&timeline), shape(&simple_cut()?));
    let fade = track_at(&timeline, 0).transition_at(seconds(2)?);
    assert_eq!(
        fade,
        Some(&Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(1, 2)?,
        })
    );
    Ok(())
}

/// L'entrant lit sa source depuis 1 s, là où celui de [`simple_cut`]
/// la lit depuis zéro : la marge que le mélange prend avant le point
/// d'entrée, et sans laquelle le rendu refuse la fixture.
#[test]
fn with_transition_gives_its_incoming_clip_the_material_the_fade_takes() -> TestResult {
    let sources = |timeline: &Timeline| -> Vec<TimeRange> {
        track_at(timeline, 0)
            .clips()
            .values()
            .map(|clip| clip.source)
            .collect()
    };
    let (faded, plain) = (sources(&with_transition()?), sources(&simple_cut()?));
    assert_eq!(faded[0], plain[0], "le sortant ne change pas");
    assert_eq!(faded[1], TimeRange::new(seconds(1)?, seconds(3)?)?);
    assert_eq!(plain[1], TimeRange::new(seconds(0)?, seconds(3)?)?);
    // La moitié du fondu tient avant le point d'entrée de l'entrant ;
    // sur `simple_cut` il n'y a rien.
    let quarter = Timecode::new(1, 4)?;
    assert!(faded[1].start() >= quarter);
    assert!(plain[1].start() < quarter);
    Ok(())
}

#[test]
fn with_text_layers_stacks_two_titles_over_the_simple_cut() -> TestResult {
    let timeline = with_text_layers()?;
    assert_eq!(timeline.duration(), seconds(5)?);
    assert_eq!(
        shape(&timeline),
        [
            (TrackKind::Video, "V1", 2, 0),
            (TrackKind::Text, "Titres", 0, 2)
        ]
    );
    let ranges: Vec<TimeRange> = track_at(&timeline, 1)
        .layers()
        .map(|layer| layer.range)
        .collect();
    assert_eq!(
        ranges,
        [
            TimeRange::new(seconds(0)?, seconds(2)?)?,
            TimeRange::new(seconds(2)?, seconds(3)?)?
        ]
    );
    Ok(())
}

#[test]
fn multitrack_stacks_video_voice_and_titles_over_five_seconds() -> TestResult {
    let timeline = multitrack()?;
    assert_eq!(timeline.duration(), seconds(5)?);
    assert_eq!(
        shape(&timeline),
        [
            (TrackKind::Video, "V1", 2, 0),
            (TrackKind::Audio, "A1", 1, 0),
            (TrackKind::Text, "Titres", 0, 2)
        ]
    );
    let segments = timeline.segments()?;
    assert_eq!(segments.len(), 2, "la voix traverse la coupe");
    assert!(segments.iter().all(|segment| segment.clips.len() == 2));
    Ok(())
}

#[test]
fn large_tiles_n_one_second_clips_without_a_gap() -> TestResult {
    let timeline = large(3)?;
    assert_eq!(timeline.duration(), seconds(3)?);
    assert_eq!(shape(&timeline), [(TrackKind::Video, "V1", 3, 0)]);
    let video = track_at(&timeline, 0);
    assert_eq!(timeline.gaps(video.id())?, []);
    let starts: Vec<Timecode> = video.clips().keys().copied().collect();
    assert_eq!(starts, [seconds(0)?, seconds(1)?, seconds(2)?]);
    let empty = large(0)?;
    assert_eq!(empty.duration(), seconds(0)?);
    assert_eq!(shape(&empty), [(TrackKind::Video, "V1", 0, 0)]);
    Ok(())
}

/// Le budget de docs/INGENIERIE.md § 4.2 se mesure sans assertions de
/// débogage, comme les bancs (SV-046) : avec elles, chaque pose rejoue
/// `check_invariants` sur l'état entier, et dix mille poses sont
/// quadratiques — des minutes, là où la fixture prend une fraction de
/// seconde.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "chaque pose rejoue check_invariants sur l'état entier : quadratique en débogage"
)]
fn large_ten_thousand_builds_within_a_second() -> TestResult {
    let started = Instant::now();
    let timeline = large(10_000)?;
    let elapsed = started.elapsed();
    assert_eq!(timeline.duration(), seconds(10_000)?);
    assert!(
        elapsed < Duration::from_secs(1),
        "construite en {elapsed:?}"
    );
    Ok(())
}

#[test]
fn a_fixture_built_twice_carries_the_same_identifiers() -> TestResult {
    for build in [simple_cut, with_transition, with_text_layers, multitrack] {
        let (mut left, mut right) = (build()?, build()?);
        assert_eq!(left.tracks(), right.tracks());
        assert_eq!(left.fresh::<TrackId>()?, right.fresh::<TrackId>()?);
    }
    Ok(())
}
