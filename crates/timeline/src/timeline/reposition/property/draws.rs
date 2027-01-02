//! Ce que le test de propriété des replacements tire au sort : deux
//! pistes vidéo de clips du même média, avec ou sans fondu, et les
//! replacements à y faire, par rang de piste, rang de clip et tick de
//! 48 kHz.

use proptest::prelude::*;

use crate::catalog::MediaCatalog;
use crate::error::Error;
use crate::ids::TrackId;
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::property::draws::speed;
use crate::timeline::reposition::tests::{media, track_mut};
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::track::TrackKind;
use crate::transition::{Transition, TransitionKind};

/// Un clip par `(écart avant lui, début de sa source, secondes de source,
/// vitesse)`.
type Spans = Vec<(i64, i64, i64, (i64, u32))>;

/// Un replacement tiré au sort : le clip par rang de piste et rang sur la
/// piste, puis l'instant visé ou le delta, au tick de 48 kHz.
#[derive(Debug, Clone, Copy)]
pub(super) enum Draw {
    Move {
        from: usize,
        pick: usize,
        to: usize,
        ticks: i64,
    },
    Slip {
        from: usize,
        pick: usize,
        ticks: i64,
    },
    Slide {
        from: usize,
        pick: usize,
        ticks: i64,
    },
}

/// Deux pistes tirées au sort, avec ou sans fondu, et les replacements à
/// y faire.
#[derive(Debug)]
pub(super) struct Setup {
    tracks: [(Spans, bool); 2],
    pub(super) draws: Vec<Draw>,
}

fn spans() -> impl Strategy<Value = Spans> {
    prop::collection::vec((0..=2i64, 0..=2i64, 1..=3i64, speed()), 1..6)
}

fn draw() -> impl Strategy<Value = Draw> {
    // Sur la trame (SV-266) : un déplacement au tick ne mesurerait que le
    // refus, jamais l'opération.
    let delta = || (-2 * 25..=2 * 25i64).prop_map(frame_ticks);
    let clip = || (0..2usize, 0..6usize);
    prop_oneof![
        (clip(), 0..2usize, (0..12 * 25i64).prop_map(frame_ticks)).prop_map(
            |((from, pick), to, ticks)| Draw::Move {
                from,
                pick,
                to,
                ticks
            }
        ),
        (clip(), delta()).prop_map(|((from, pick), ticks)| Draw::Slip { from, pick, ticks }),
        (clip(), delta()).prop_map(|((from, pick), ticks)| Draw::Slide { from, pick, ticks }),
    ]
}

/// Deux pistes d'un à cinq clips de 1 à 3 s de source, prise de 0 à 2 s
/// dans un média de 6 s, espacés de 0 à 2 s, avec ou sans fondu sur
/// chaque coupe ; puis un à six replacements de −2 s à 2 s, ou vers un
/// instant de 0 à 12 s. Tout tient dans une base sous `u32` : aucun
/// débordement possible, donc chaque échec est une faute de logique.
pub(super) fn setup() -> impl Strategy<Value = Setup> {
    (
        [(spans(), any::<bool>()), (spans(), any::<bool>())],
        prop::collection::vec(draw(), 1..=6),
    )
        .prop_map(|(tracks, draws)| Setup { tracks, draws })
}

/// Pose les clips bout à bout, tous de `media`, et un fondu d'un quart de
/// seconde sur chaque coupe où il tient.
fn build(
    timeline: &mut Timeline,
    media: &MediaRef,
    spans: &Spans,
    fades: bool,
) -> Result<TrackId, Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut position = seconds(0)?;
    let mut cuts = Vec::new();
    for (rank, &(gap, start, seconds, (num, den))) in spans.iter().enumerate() {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.media = media.id;
        clip.source = TimeRange::new(Timecode::new(start, 1)?, clip.source.duration())?;
        clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
        clip.speed = Ratio::new(num, den)?;
        timeline.add_clip(track, clip.clone())?;
        // Une coupe est la fin d'un clip : le premier, même à zéro, n'en
        // suit aucun.
        if rank > 0 && gap == 0 && fades {
            cuts.push(clip.position);
        }
        position = clip.timeline_range()?.end();
    }
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 4)?,
    };
    for cut in cuts {
        match track_mut(timeline, track)?.set_transition(cut, fade.clone()) {
            // Une seconde de source à vitesse 24000/1001 dure 1001/24000 s :
            // le fondu n'y tient pas, la coupe reste sèche.
            Ok(_) | Err(Error::TransitionTooLong { .. }) => {}
            Err(other) => return Err(other),
        }
    }
    Ok(track)
}

/// La timeline de `setup`, ses deux pistes, et le catalogue de son seul
/// média, de six secondes.
pub(super) fn assemble(setup: &Setup) -> Result<(Timeline, [TrackId; 2], MediaCatalog), Error> {
    let mut timeline = timeline()?;
    let media = media(timeline.fresh()?, 6)?;
    let [(first, first_fades), (second, second_fades)] = &setup.tracks;
    let tracks = [
        build(&mut timeline, &media, first, *first_fades)?,
        build(&mut timeline, &media, second, *second_fades)?,
    ];
    Ok((timeline, tracks, [media].into_iter().collect()))
}
