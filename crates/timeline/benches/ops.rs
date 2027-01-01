//! Les opérations de la timeline sur dix mille clips : le banc du budget
//! « < 1 ms par opération, O(log n) » de docs/INGENIERIE.md § 4.2, dont
//! les mesures de référence sont consignées dans `docs/perf/timeline.md`.
//!
//! Tout se joue sur [`fixtures::large`] à 10 000 clips, au milieu de la
//! timeline : 5 000,5 s traverse le clip 5 000, et la moitié des clips le
//! suit — le pire cas d'un recul. Les lectures — [`Track::clip_at`],
//! [`Track::clips_in`], [`Timeline::clips_at`], [`Timeline::segments`] —
//! partagent une timeline construite une fois. Chaque écriture —
//! [`Timeline::insert`] sans ripple, [`Timeline::overwrite`],
//! [`Timeline::split`], [`Timeline::remove_clip`] — part d'une timeline
//! fraîche, reconstruite hors du chronomètre : la timeline ne se clone pas,
//! elle porte son générateur d'identifiants. Le clip posé se tire de la
//! timeline qu'il rejoint, pour que la scission d'une insertion ne tire pas
//! le même identifiant.
//!
//! Aucun `unwrap` : ce que le domaine refuse remonte de `main`, et une
//! écriture est jouée une fois à blanc avant d'être chronométrée — un refus
//! arrête le banc au lieu d'être mesuré comme une opération.

use std::hint::black_box;

use criterion::{BatchSize, Criterion};
use svarog_timeline::fixtures;
use svarog_timeline::{
    Clip, ClipId, Error, Insertion, Ratio, TimeRange, Timecode, Timeline, TrackId,
};

/// Dix mille clips d'une seconde, `[0, 10 000)` s. `u16` : convertible
/// sans faute en `usize` pour la fixture et en `i64` pour l'instant.
const CLIPS: u16 = 10_000;

/// Ce qui empêche un banc de mesurer : la fixture n'a pas la forme
/// attendue, ou le domaine refuse l'opération jouée à blanc.
#[derive(Debug, thiserror::Error)]
enum BenchError {
    #[error(transparent)]
    Domain(#[from] Error),
    #[error("large({CLIPS}) : aucun clip en {at:?} s")]
    NoClipAt { at: Timecode },
}

/// Où mesurer : la piste, l'instant au milieu de la timeline et le clip
/// que cet instant traverse. La fixture est déterministe : les mêmes
/// identifiants dans chaque timeline reconstruite.
#[derive(Clone, Copy)]
struct Site {
    track: TrackId,
    at: Timecode,
    clip: ClipId,
}

/// 5 000,5 s : le milieu de la timeline, strictement à l'intérieur du clip
/// 5 000.
fn middle() -> Result<Timecode, Error> {
    Timecode::new(i64::from(CLIPS) + 1, 2)
}

fn site(timeline: &Timeline) -> Result<Site, BenchError> {
    let at = middle()?;
    let (track, clip) = timeline
        .clips_at(at)
        .next()
        .ok_or(BenchError::NoClipAt { at })?;
    Ok(Site {
        track: track.id(),
        at,
        clip: clip.id,
    })
}

/// La timeline de dix mille clips et un clip d'une seconde à y poser,
/// aux identifiants de cette timeline.
fn fresh() -> Result<(Timeline, Clip), Error> {
    let mut timeline = fixtures::large(usize::from(CLIPS))?;
    let clip = Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?,
        position: Timecode::new(0, 1)?,
        speed: Ratio::default(),
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    Ok((timeline, clip))
}

/// Chronomètre `op` sur une timeline fraîche à chaque itération. La
/// reconstruction reste hors du chronomètre, et la timeline usée est
/// libérée après lui (`iter_batched_ref`).
fn write<O>(
    criterion: &mut Criterion,
    name: &str,
    op: impl Fn(&mut Timeline, Clip) -> Result<O, Error>,
) -> Result<(), BenchError> {
    let (mut timeline, clip) = fresh()?;
    op(&mut timeline, clip)?;
    criterion.bench_function(name, |bencher| {
        bencher.iter_batched_ref(
            fresh,
            |input| {
                input
                    .as_mut()
                    .ok()
                    .map(|(timeline, clip)| op(timeline, clip.clone()))
            },
            BatchSize::PerIteration,
        );
    });
    Ok(())
}

fn reads(criterion: &mut Criterion) -> Result<(), BenchError> {
    let timeline = fixtures::large(usize::from(CLIPS))?;
    let site = site(&timeline)?;
    let track = timeline
        .track(site.track)
        .ok_or(Error::UnknownTrack { track: site.track })?;
    // `[4 999,5, 5 001,5)` : trois clips, dont deux entamés.
    let around = TimeRange::new(
        site.at.checked_sub(Timecode::new(1, 1)?)?,
        Timecode::new(2, 1)?,
    )?;
    criterion.bench_function("clip_at", |bencher| {
        bencher.iter(|| track.clip_at(black_box(site.at)));
    });
    criterion.bench_function("clips_in", |bencher| {
        bencher.iter(|| track.clips_in(black_box(around)).count());
    });
    criterion.bench_function("clips_at", |bencher| {
        bencher.iter(|| timeline.clips_at(black_box(site.at)).count());
    });
    criterion.bench_function("segments", |bencher| {
        bencher.iter(|| timeline.segments());
    });
    Ok(())
}

fn writes(criterion: &mut Criterion) -> Result<(), BenchError> {
    let site = site(&fresh()?.0)?;
    let insertion = Insertion {
        track: site.track,
        at: site.at,
        ripple_all_tracks: false,
    };
    write(criterion, "insert", move |timeline, clip| {
        timeline.insert(clip, insertion)
    })?;
    write(criterion, "overwrite", move |timeline, clip| {
        timeline.overwrite(site.track, site.at, clip)
    })?;
    write(criterion, "split", move |timeline, _| {
        timeline.split(site.track, site.at)
    })?;
    write(criterion, "remove_clip", move |timeline, _| {
        timeline.remove_clip(site.clip).ok_or(Error::NoClipAt {
            track: site.track,
            at: site.at,
        })
    })
}

fn main() -> Result<(), BenchError> {
    let mut criterion = Criterion::default().configure_from_args();
    reads(&mut criterion)?;
    writes(&mut criterion)?;
    criterion.final_summary();
    Ok(())
}
