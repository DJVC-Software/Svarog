//! La propriété du rognage, tenue sous `proptest` : après chaque rognage
//! tiré au sort, les invariants passent et aucune paire de clips ne se
//! chevauche ; sans ripple, aucun autre clip n'a bougé ; avec ripple, le
//! clip garde sa position et ce qui commençait à son ancienne fin ou après
//! a suivi de ce qu'il a gagné ou perdu ; la borne déplacée est là où
//! `delta` la met, l'autre où elle était, et la source a suivi à la
//! vitesse près — vérifié en produits en croix, sans l'arithmétique que
//! `Clip::trimmed` emploie ; sur refus, la piste est telle qu'avant.
//!
//! Mille cas, chacun une piste tirée au sort et un à six rognages : des
//! milliers de rognages sur des pistes petites, où les voisins, les
//! fondus, les trous, la source à zéro et la fin du média se rencontrent
//! souvent.

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::property::draws::speed;
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::timeline::trim::tests::{clips_of, media, track_mut, track_of};
use crate::timeline::trim::{Trim, TrimMode};
use crate::track::TrackKind;
use crate::transition::{Transition, TransitionKind};
use crate::trim::Edge;

/// Un clip par `(écart avant lui, début de sa source, secondes de source,
/// vitesse)`.
type Spans = Vec<(i64, i64, i64, (i64, u32))>;

/// Un clip relu : identifiant, intervalle sur la piste.
type Seen = (ClipId, TimeRange);

/// Un rognage tiré au sort : le clip par rang, la borne, le delta au tick
/// de 48 kHz, le mode.
#[derive(Debug, Clone, Copy)]
struct Draw {
    pick: usize,
    edge: Edge,
    ticks: i64,
    mode: TrimMode,
}

/// Une piste d'un à sept clips de 1 à 3 s de source, prise de 0 à 2 s
/// dans un média de 6 s, espacés de 0 à 2 s, avec ou sans fondu sur
/// chaque coupe ; puis un à six rognages de −2 s à 2 s. Tout tient dans
/// une base sous `u32` : aucun débordement possible, donc chaque échec est
/// une faute de logique.
fn spans_and_draws() -> impl Strategy<Value = (Spans, bool, Vec<Draw>)> {
    let spans = prop::collection::vec((0..=2i64, 0..=2i64, 1..=3i64, speed()), 1..8);
    let draw = (
        0..8usize,
        any::<bool>(),
        // Sur la trame (SV-266) : rogner déplace une borne de clip.
        (-2 * 25..=2 * 25i64).prop_map(frame_ticks),
        any::<bool>(),
    )
        .prop_map(|(pick, out, ticks, ripple)| Draw {
            pick,
            edge: if out { Edge::Out } else { Edge::In },
            ticks,
            mode: if ripple {
                TrimMode::Ripple
            } else {
                TrimMode::Plain
            },
        });
    (spans, any::<bool>(), prop::collection::vec(draw, 1..=6))
}

/// Pose les clips bout à bout, tous du même média de six secondes, et un
/// fondu d'un quart de seconde sur chaque coupe qui le supporte.
fn build(
    timeline: &mut Timeline,
    spans: &Spans,
    fades: bool,
) -> Result<(TrackId, MediaRef), Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let media = media(timeline.fresh()?, 6)?;
    let mut position = seconds(0)?;
    let mut cuts = Vec::new();
    for &(gap, start, seconds, (num, den)) in spans {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.media = media.id;
        clip.source = TimeRange::new(Timecode::new(start, 1)?, clip.source.duration())?;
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
    Ok((track, media))
}

/// Les clips tels que relus, par instant de début.
fn seen(clips: &[Clip]) -> Result<Vec<Seen>, Error> {
    clips
        .iter()
        .map(|clip| Ok((clip.id, clip.timeline_range()?)))
        .collect()
}

/// Ce que la piste doit porter après le rognage réussi de `whole` : la
/// borne déplacée de `delta`, l'autre en place ; sans ripple, les autres
/// tels quels ; avec ripple, le clip à sa position et ce qui commençait à
/// son ancienne fin ou après décalé de ce qu'il gagne ou perd. Calculé sur
/// les intervalles, jamais par la géométrie de `Clip`.
fn expected(was: &[Clip], whole: &Clip, trim: Trim) -> Result<Vec<Seen>, Error> {
    let old = whole.timeline_range()?;
    let played = match (trim.edge, trim.mode) {
        (Edge::In, TrimMode::Plain) => {
            TimeRange::between(old.start().checked_add(trim.delta)?, old.end())?
        }
        (Edge::In, TrimMode::Ripple) => {
            TimeRange::between(old.start(), old.end().checked_sub(trim.delta)?)?
        }
        (Edge::Out, _) => TimeRange::between(old.start(), old.end().checked_add(trim.delta)?)?,
    };
    let shift = match trim.mode {
        TrimMode::Plain => seconds(0)?,
        TrimMode::Ripple => played.end().checked_sub(old.end())?,
    };
    let mut clips = vec![(whole.id, played)];
    for clip in was.iter().filter(|clip| clip.id != whole.id) {
        let range = clip.timeline_range()?;
        let range = if old.end() <= range.start() {
            TimeRange::new(range.start().checked_add(shift)?, range.duration())?
        } else {
            range
        };
        clips.push((clip.id, range));
    }
    clips.sort_by_key(|(_, range)| range.start());
    Ok(clips)
}

/// La source de `trimmed` a suivi la borne déplacée de `whole` à la
/// vitesse près, l'autre borne en place : `après − avant = delta × speed`,
/// en produits en croix sur `i128`, sans l'arithmétique que
/// `Clip::trimmed` emploie.
fn source_followed(whole: &Clip, trimmed: &Clip, trim: Trim) -> Result<(), TestCaseError> {
    let (was, now) = (whole.source, trimmed.source);
    let (moved, fixed) = match trim.edge {
        Edge::In => ((was.start(), now.start()), (was.end(), now.end())),
        Edge::Out => ((was.end(), now.end()), (was.start(), now.start())),
    };
    prop_assert_eq!(fixed.1, fixed.0, "l'autre borne de la source reste");
    let terms = |time: Timecode| (i128::from(time.num()), i128::from(time.den().get()));
    let ((now_num, now_den), (was_num, was_den)) = (terms(moved.1), terms(moved.0));
    let (delta_num, delta_den) = terms(trim.delta);
    let (speed_num, speed_den) = (
        i128::from(whole.speed.num()),
        i128::from(whole.speed.den().get()),
    );
    prop_assert_eq!(
        (now_num * was_den - was_num * now_den) * delta_den * speed_den,
        delta_num * speed_num * now_den * was_den,
        "{:?} − {:?} ≠ {:?} × {:?}",
        moved.1,
        moved.0,
        trim.delta,
        whole.speed
    );
    Ok(())
}

/// Oracle indépendant de `check_invariants` : aucune paire de clips ne
/// partage un instant.
fn no_pair_overlaps(clips: &[Seen]) -> Result<(), TestCaseError> {
    for (i, (_, a)) in clips.iter().enumerate() {
        for (_, b) in &clips[i + 1..] {
            prop_assert!(
                a.end() <= b.start() || b.end() <= a.start(),
                "{a:?} et {b:?} se chevauchent"
            );
        }
    }
    Ok(())
}

/// Un refus que la règle prévoit, dans le mode et sur la borne où elle
/// s'applique.
fn refusal_fits(error: &Error, trim: Trim) -> bool {
    let extends = match trim.edge {
        Edge::In => trim.delta.num() < 0,
        Edge::Out => trim.delta.num() > 0,
    };
    match error {
        Error::Collision { .. } => trim.mode == TrimMode::Plain,
        Error::SourceExhausted { .. } => extends,
        Error::EmptyRange { .. } | Error::TransitionTooLong { .. } => true,
        _ => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn trim_keeps_the_invariants_and_moves_only_what_it_should(
        (spans, fades, draws) in spans_and_draws()
    ) {
        let mut timeline = timeline()?;
        let (track, media) = build(&mut timeline, &spans, fades)?;
        for draw in draws {
            let was = clips_of(&timeline, track)?;
            let whole = &was[draw.pick % was.len()];
            let trim = Trim {
                edge: draw.edge,
                delta: Timecode::new(draw.ticks, 48_000)?,
                mode: draw.mode,
            };
            let before = track_of(&timeline, track)?.clone();
            match timeline.trim(whole.id, trim, &media) {
                Ok(()) => {
                    let now = clips_of(&timeline, track)?;
                    prop_assert_eq!(&seen(&now)?, &expected(&was, whole, trim)?);
                    let trimmed = now.iter().find(|clip| clip.id == whole.id);
                    let trimmed = trimmed.ok_or_else(|| TestCaseError::fail("clip rogné absent"))?;
                    source_followed(whole, trimmed, trim)?;
                    no_pair_overlaps(&seen(&now)?)?;
                }
                Err(error) if refusal_fits(&error, trim) => {
                    prop_assert_eq!(track_of(&timeline, track)?, &before, "rien d'écrit sur refus");
                }
                Err(other) => return Err(TestCaseError::fail(other.to_string())),
            }
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
        }
    }
}
