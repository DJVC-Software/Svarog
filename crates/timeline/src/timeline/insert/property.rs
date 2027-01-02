//! La propriété de l'insertion, tenue sous `proptest` : après chaque
//! insertion tirée au sort, les invariants passent, aucune paire de clips
//! ne se chevauche, et la somme des durées timeline de tous les clips vaut
//! la somme d'avant plus la durée du clip inséré — ou, sur refus, la somme
//! d'avant exactement.
//!
//! Mille cas, chacun une timeline tirée au sort et une à quatre insertions :
//! des milliers d'insertions sur des pistes petites, où les coupes, les
//! fondus, les trous et le verrou se rencontrent souvent, plutôt que mille
//! insertions sur une seule piste devenue un mur de clips.

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::error::Error;
use crate::ids::TrackId;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::insert::tests::{insertion, track_mut};
use crate::timeline::property::draws::speed;
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::track::TrackKind;
use crate::transition::{Transition, TransitionKind};

/// Un clip par `(écart avant lui, secondes de source, vitesse)`.
type Spans = Vec<(i64, i64, (i64, u32))>;

/// Une insertion tirée au sort : la piste par rang, l'instant au tick de
/// 48 kHz, le clip par ses secondes de source et sa vitesse.
#[derive(Debug, Clone, Copy)]
struct Draw {
    pick: usize,
    ticks: i64,
    seconds: i64,
    speed: (i64, u32),
    ripple: bool,
}

/// Une à trois pistes de zéro à cinq clips, espacés de 0 à 2 s, avec ou
/// sans fondu sur chaque coupe, la première éventuellement verrouillée ;
/// puis une à quatre insertions. Tout tient dans une base sous `u32` :
/// aucun débordement possible, donc chaque échec est une faute de logique.
fn tracks_and_draws() -> impl Strategy<Value = (Vec<(Spans, bool)>, bool, Vec<Draw>)> {
    let spans = prop::collection::vec((0..=2i64, 1..=3i64, speed()), 0..6);
    let draw = (
        0..3usize,
        // Sur la trame (SV-266), comme tous les tirages d'instant.
        (0..30 * 25i64).prop_map(frame_ticks),
        1..=3i64,
        speed(),
        any::<bool>(),
    )
        .prop_map(|(pick, ticks, seconds, speed, ripple)| Draw {
            pick,
            ticks,
            seconds,
            speed,
            ripple,
        });
    (
        prop::collection::vec((spans, any::<bool>()), 1..=3),
        // Une fois sur quatre : assez pour rencontrer le verrou, pas au point
        // que la moitié des insertions s'arrêtent avant d'écrire.
        prop::bool::weighted(0.25),
        prop::collection::vec(draw, 1..=4),
    )
}

/// Pose les clips d'une piste bout à bout et un fondu d'un quart de
/// seconde sur chaque coupe qui le supporte.
fn build(timeline: &mut Timeline, spans: &Spans, fades: bool) -> Result<TrackId, Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut position = seconds(0)?;
    let mut cuts = Vec::new();
    for &(gap, seconds, (num, den)) in spans {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
        clip.speed = Ratio::new(num, den)?;
        timeline.add_clip(track, clip.clone())?;
        if gap == 0 && fades {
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
            Ok(_) | Err(Error::NoCutAt { .. } | Error::TransitionTooLong { .. }) => {}
            Err(other) => return Err(other),
        }
    }
    Ok(track)
}

/// Somme des durées timeline de tous les clips, et leur nombre.
fn totals(timeline: &Timeline) -> Result<(Timecode, usize), Error> {
    let mut sum = seconds(0)?;
    let mut count = 0;
    for clip in timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values())
    {
        sum = sum.checked_add(clip.timeline_range()?.duration())?;
        count += 1;
    }
    Ok((sum, count))
}

/// Oracle indépendant de `check_invariants` : sur chaque piste, aucune
/// paire de clips ne partage un instant.
fn no_pair_overlaps(timeline: &Timeline) -> Result<(), TestCaseError> {
    for track in timeline.tracks() {
        let mut ranges = Vec::with_capacity(track.clips().len());
        for clip in track.clips().values() {
            ranges.push(clip.timeline_range()?);
        }
        for (i, a) in ranges.iter().enumerate() {
            for b in &ranges[i + 1..] {
                prop_assert!(
                    a.end() <= b.start() || b.end() <= a.start(),
                    "{a:?} et {b:?} se chevauchent"
                );
            }
        }
    }
    Ok(())
}

/// Parmi les pistes que l'insertion reculera, celles dont un clip est
/// traversé par `at` : une scission, donc un clip de plus, par piste.
fn expected_splits(timeline: &Timeline, target: TrackId, at: Timecode, ripple: bool) -> usize {
    timeline
        .tracks()
        .iter()
        .filter(|track| track.id() == target || (ripple && !track.locked))
        .filter(|track| track.clip_around(at).is_ok())
        .count()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn insert_keeps_the_invariants_and_adds_exactly_its_duration(
        (tracks, lock_first, draws) in tracks_and_draws()
    ) {
        let mut timeline = timeline()?;
        let mut ids = Vec::with_capacity(tracks.len());
        for (spans, fades) in &tracks {
            ids.push(build(&mut timeline, spans, *fades)?);
        }
        if lock_first {
            track_mut(&mut timeline, ids[0])?.locked = true;
        }
        for draw in draws {
            let target = ids[draw.pick % ids.len()];
            let at = Timecode::new(draw.ticks, 48_000)?;
            let mut clip = seconds_at(&mut timeline, 0, draw.seconds)?;
            clip.speed = Ratio::new(draw.speed.0, draw.speed.1)?;
            let added = clip.timeline_range()?.duration();
            let splits = expected_splits(&timeline, target, at, draw.ripple);
            let (sum, count) = totals(&timeline)?;
            match timeline.insert(clip.clone(), insertion(target, at, draw.ripple)) {
                Ok(id) => {
                    prop_assert_eq!(id, clip.id);
                    let expected = (sum.checked_add(added)?, count + 1 + splits);
                    prop_assert_eq!(totals(&timeline)?, expected);
                }
                Err(Error::TrackLocked { track }) => {
                    prop_assert_eq!(track, target);
                    prop_assert!(lock_first && target == ids[0]);
                    prop_assert_eq!(totals(&timeline)?, (sum, count));
                }
                Err(Error::TransitionTooLong { .. }) => {
                    prop_assert_eq!(totals(&timeline)?, (sum, count), "rien d'écrit sur refus");
                }
                Err(other) => return Err(TestCaseError::fail(other.to_string())),
            }
            no_pair_overlaps(&timeline)?;
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
        }
    }
}
