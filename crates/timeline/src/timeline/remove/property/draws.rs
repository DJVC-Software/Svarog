//! Ce que le test de propriété des retraits tire au sort : une timeline —
//! des pistes vidéo de clips, avec ou sans fondu, la première
//! éventuellement verrouillée, une piste texte de clips et de calques — et
//! les retraits à y faire, par rang de piste, rang de clip et tick de
//! 48 kHz.

use proptest::prelude::*;

use crate::error::Error;
use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::property::draws::speed;
use crate::timeline::remove::tests::track_mut;
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::track::TrackKind;
use crate::track::tests::layer_at;
use crate::transition::{Transition, TransitionKind};

/// Un clip par `(écart avant lui, secondes de source, vitesse)`.
type Spans = Vec<(i64, i64, (i64, u32))>;

/// Un retrait tiré au sort : la piste par rang, le clip par rang sur la
/// piste, l'intervalle par son tick de 48 kHz et ses secondes.
#[derive(Debug, Clone, Copy)]
pub(super) enum Draw {
    RippleDelete {
        pick: usize,
        clip: usize,
    },
    Lift {
        pick: usize,
        ticks: i64,
        seconds: i64,
    },
    Extract {
        ticks: i64,
        seconds: i64,
    },
}

/// Une timeline tirée au sort : des pistes vidéo de clips, avec ou sans
/// fondu, la première éventuellement verrouillée, une piste texte de clips
/// et de calques par `(écart, secondes)`, et les retraits à y faire.
#[derive(Debug)]
pub(super) struct Setup {
    tracks: Vec<(Spans, bool)>,
    pub(super) lock_first: bool,
    text: (Spans, Vec<(i64, i64)>),
    pub(super) draws: Vec<Draw>,
}

fn spans() -> impl Strategy<Value = Spans> {
    prop::collection::vec((0..=2i64, 1..=3i64, speed()), 0..6)
}

fn draw() -> impl Strategy<Value = Draw> {
    // Sur la trame, et non au tick : une borne de clip hors grille est
    // refusée depuis SV-266, et un tirage au tick ne mesurerait plus que ce
    // refus.
    let ticks = || (0..30 * 25i64).prop_map(frame_ticks);
    prop_oneof![
        (0..4usize, 0..6usize).prop_map(|(pick, clip)| Draw::RippleDelete { pick, clip }),
        (0..4usize, ticks(), 1..=3i64).prop_map(|(pick, ticks, seconds)| Draw::Lift {
            pick,
            ticks,
            seconds
        }),
        (ticks(), 1..=3i64).prop_map(|(ticks, seconds)| Draw::Extract { ticks, seconds }),
    ]
}

/// Tout tient dans une base sous `u32` : aucun débordement possible, donc
/// chaque échec est une faute de logique.
pub(super) fn setup() -> impl Strategy<Value = Setup> {
    (
        prop::collection::vec((spans(), any::<bool>()), 1..=3),
        // Une fois sur quatre : assez pour rencontrer le verrou, pas au point
        // que la moitié des retraits s'arrêtent avant d'écrire.
        prop::bool::weighted(0.25),
        (spans(), prop::collection::vec((0..=2i64, 1..=2i64), 0..5)),
        prop::collection::vec(draw(), 1..=4),
    )
        .prop_map(|(tracks, lock_first, text, draws)| Setup {
            tracks,
            lock_first,
            text,
            draws,
        })
}

/// Pose les clips d'une piste bout à bout et, avec `fades`, un fondu d'un
/// quart de seconde sur chaque coupe qui le supporte.
fn build(
    timeline: &mut Timeline,
    kind: TrackKind,
    spans: &Spans,
    fades: bool,
) -> Result<TrackId, Error> {
    let track = timeline.add_track(kind, "V")?;
    let mut position = seconds(0)?;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 4)?,
    };
    for &(gap, seconds, (num, den)) in spans {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
        clip.speed = Ratio::new(num, den)?;
        timeline.add_clip(track, clip.clone())?;
        if gap == 0 && fades {
            match track_mut(timeline, track)?.set_transition(clip.position, fade.clone()) {
                Ok(_) | Err(Error::NoCutAt { .. } | Error::TransitionTooLong { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        position = clip.timeline_range()?.end();
    }
    Ok(track)
}

/// La timeline de `setup`, et ses pistes dans l'ordre d'empilement.
pub(super) fn assemble(setup: &Setup) -> Result<(Timeline, Vec<TrackId>), Error> {
    let mut timeline = timeline()?;
    let mut ids = Vec::with_capacity(setup.tracks.len() + 1);
    for (spans, fades) in &setup.tracks {
        ids.push(build(&mut timeline, TrackKind::Video, spans, *fades)?);
    }
    if setup.lock_first {
        track_mut(&mut timeline, ids[0])?.locked = true;
    }
    let text = build(&mut timeline, TrackKind::Text, &setup.text.0, false)?;
    let mut position = seconds(0)?;
    for &(gap, seconds) in &setup.text.1 {
        let mut layer = layer_at(&mut timeline.ids, 0, seconds)?;
        let start = position.checked_add(Timecode::new(gap, 1)?)?;
        layer.range = TimeRange::new(start, layer.range.duration())?;
        position = layer.range.end();
        track_mut(&mut timeline, text)?.add_layer(layer)?;
    }
    ids.push(text);
    Ok((timeline, ids))
}
