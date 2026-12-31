//! La propriété des trois replacements, tenue sous `proptest` : après
//! chaque déplacement, slip ou slide tiré au sort, les invariants passent
//! et seuls les clips que l'opération nomme ont changé — le clip déplacé,
//! à `at` sur la piste visée, tel quel par ailleurs ; le clip glissé, sa
//! source décalée de `delta` et sa place intacte ; le clip slidé et ses
//! deux voisins, lui décalé de `delta`, les bornes extérieures des voisins
//! en place, leurs sources suivant à leur vitesse — vérifié en produits en
//! croix, sans l'arithmétique que `Clip::trimmed` emploie —, et la somme
//! des durées de la piste et sa fin celles d'avant ; sur refus, rien n'a
//! changé.
//!
//! Mille cas, chacun deux pistes tirées au sort et un à six replacements
//! (`draws`) : des milliers de replacements sur des pistes petites, où les
//! voisins, les fondus, les trous, la source à zéro et la fin du média se
//! rencontrent souvent.

use std::collections::BTreeMap;

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::catalog::{MediaCatalog, MediaLookup};
use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::reposition::Move;
use crate::timeline::reposition::tests::clips_of;
use crate::timeline::tests::seconds;

use self::draws::{Draw, assemble, setup};

mod draws;

/// Chaque clip posé, avec sa piste, relu sur les pistes.
type Seen = BTreeMap<ClipId, (TrackId, Clip)>;

fn seen(timeline: &Timeline) -> Seen {
    let mut seen = BTreeMap::new();
    for track in timeline.tracks() {
        for clip in track.clips().values() {
            seen.insert(clip.id, (track.id(), clip.clone()));
        }
    }
    seen
}

/// Somme des durées timeline des clips de la piste, et sa fin.
fn measure(timeline: &Timeline, track: TrackId) -> Result<(Timecode, Option<Timecode>), Error> {
    let mut sum = seconds(0)?;
    let mut end = None;
    for clip in clips_of(timeline, track)? {
        let range = clip.timeline_range()?;
        sum = sum.checked_add(range.duration())?;
        end = end.max(Some(range.end()));
    }
    Ok((sum, end))
}

/// Un replacement à faire sur la timeline telle qu'elle est.
#[derive(Debug, Clone, Copy)]
enum Op {
    Move(Move),
    Slip(Timecode),
    Slide(Timecode),
}

/// Le replacement que `draw` fait, et le clip qu'il vise ; `None` si la
/// piste tirée n'a pas de clip.
fn plan(
    timeline: &Timeline,
    tracks: [TrackId; 2],
    draw: Draw,
) -> Result<Option<(Clip, Op)>, Error> {
    let (from, pick, op) = match draw {
        Draw::Move {
            from,
            pick,
            to,
            ticks,
        } => {
            let at = Timecode::new(ticks, 48_000)?;
            let track = tracks[to];
            (from, pick, Op::Move(Move { track, at }))
        }
        Draw::Slip { from, pick, ticks } => (from, pick, Op::Slip(Timecode::new(ticks, 48_000)?)),
        Draw::Slide { from, pick, ticks } => (from, pick, Op::Slide(Timecode::new(ticks, 48_000)?)),
    };
    let clips = clips_of(timeline, tracks[from])?;
    Ok(clips
        .get(pick % clips.len().max(1))
        .map(|clip| (clip.clone(), op)))
}

impl Op {
    fn run(
        self,
        timeline: &mut Timeline,
        whole: &Clip,
        catalog: &MediaCatalog,
    ) -> Result<(), Error> {
        let media = catalog.media_of(whole)?;
        match self {
            Self::Move(to) => timeline.move_clip(whole.id, to, media),
            Self::Slip(delta) => timeline.slip(whole.id, delta, media),
            Self::Slide(delta) => timeline.slide(whole.id, delta, catalog),
        }
    }

    /// Un refus que la règle prévoit pour cette opération.
    fn refusal_fits(self, error: &Error) -> bool {
        matches!(
            (self, error),
            (Self::Move(_), Error::Collision { .. })
                | (Self::Slip(_), Error::SourceExhausted { .. })
                | (
                    Self::Slide(_),
                    Error::NoNeighbour { .. }
                        | Error::SourceExhausted { .. }
                        | Error::EmptyRange { .. }
                        | Error::TransitionTooLong { .. },
                )
        )
    }

    /// Ce que les pistes doivent porter après le replacement réussi de
    /// `whole`, calculé sur `before` sans la géométrie de `Clip`.
    fn expected(self, before: &Seen, whole: &Clip) -> Result<Seen, TestCaseError> {
        let mut expected = before.clone();
        let Some(&(track, _)) = before.get(&whole.id) else {
            return Err(TestCaseError::fail("clip visé absent"));
        };
        match self {
            Self::Move(to) => {
                let moved = Clip {
                    position: to.at,
                    ..whole.clone()
                };
                expected.insert(whole.id, (to.track, moved));
            }
            Self::Slip(delta) => {
                let start = whole.source.start().checked_add(delta)?;
                let source = TimeRange::new(start, whole.source.duration())?;
                expected.insert(
                    whole.id,
                    (
                        track,
                        Clip {
                            source,
                            ..whole.clone()
                        },
                    ),
                );
            }
            Self::Slide(delta) => {
                let moved = Clip {
                    position: whole.position.checked_add(delta)?,
                    ..whole.clone()
                };
                expected.insert(whole.id, (track, moved));
            }
        }
        Ok(expected)
    }
}

/// `now − was = delta × speed`, en produits en croix sur `i128`.
fn followed(
    was: Timecode,
    now: Timecode,
    delta: Timecode,
    speed: Ratio,
) -> Result<(), TestCaseError> {
    let terms = |time: Timecode| (i128::from(time.num()), i128::from(time.den().get()));
    let ((now_num, now_den), (was_num, was_den)) = (terms(now), terms(was));
    let (delta_num, delta_den) = terms(delta);
    let (speed_num, speed_den) = (i128::from(speed.num()), i128::from(speed.den().get()));
    prop_assert_eq!(
        (now_num * was_den - was_num * now_den) * delta_den * speed_den,
        delta_num * speed_num * now_den * was_den,
        "{:?} − {:?} ≠ {:?} × {:?}",
        now,
        was,
        delta,
        speed
    );
    Ok(())
}

/// Les deux voisins de `whole` sur sa piste dans `before` : le dernier à
/// commencer avant lui, le premier à commencer après.
fn neighbours(before: &Seen, track: TrackId, whole: &Clip) -> (Option<Clip>, Option<Clip>) {
    let same_track = before
        .values()
        .filter(|(on, _)| *on == track)
        .map(|(_, clip)| clip.clone());
    let previous = same_track
        .clone()
        .filter(|clip| clip.position < whole.position)
        .max_by_key(|clip| clip.position);
    let next = same_track
        .filter(|clip| clip.position > whole.position)
        .min_by_key(|clip| clip.position);
    (previous, next)
}

/// Après un slide réussi de `whole` par `delta` : le précédent finit
/// `delta` plus loin, le suivant commence `delta` plus loin, leurs autres
/// bornes en place, leurs sources ayant suivi à leur vitesse. Rend `now`
/// avec les deux voisins remis tels qu'avant, pour que le reste se compare
/// à ce que `Op::expected` attend.
fn slid_neighbours(
    (before, now): (&Seen, &Seen),
    (track, whole): (TrackId, &Clip),
    delta: Timecode,
) -> Result<Seen, TestCaseError> {
    let (Some(previous), Some(next)) = neighbours(before, track, whole) else {
        return Err(TestCaseError::fail("slide réussi sans voisin"));
    };
    let mut rest = now.clone();
    for (was, is_previous) in [(previous, true), (next, false)] {
        let Some(&(on, ref is)) = now.get(&was.id) else {
            return Err(TestCaseError::fail("voisin parti"));
        };
        prop_assert_eq!(on, track);
        let (was_range, is_range) = (was.timeline_range()?, is.timeline_range()?);
        if is_previous {
            prop_assert_eq!(is_range.start(), was_range.start(), "le début du précédent");
            prop_assert_eq!(is_range.end(), was_range.end().checked_add(delta)?);
            prop_assert_eq!(is.source.start(), was.source.start());
            followed(was.source.end(), is.source.end(), delta, was.speed)?;
        } else {
            prop_assert_eq!(is_range.end(), was_range.end(), "la fin du suivant");
            prop_assert_eq!(is_range.start(), was_range.start().checked_add(delta)?);
            prop_assert_eq!(is.source.end(), was.source.end());
            followed(was.source.start(), is.source.start(), delta, was.speed)?;
        }
        prop_assert_eq!(
            (is.id, is.media, is.speed, is.enabled),
            (was.id, was.media, was.speed, was.enabled)
        );
        rest.insert(was.id, (on, was));
    }
    Ok(rest)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn repositions_keep_the_invariants_and_move_only_what_they_name(setup in setup()) {
        let (mut timeline, tracks, catalog) = assemble(&setup)?;
        for draw in setup.draws {
            let Some((whole, op)) = plan(&timeline, tracks, draw)? else {
                continue;
            };
            let before = seen(&timeline);
            let Some(&(track, _)) = before.get(&whole.id) else {
                return Err(TestCaseError::fail("clip visé absent"));
            };
            let measured = measure(&timeline, track)?;
            match op.run(&mut timeline, &whole, &catalog) {
                Ok(()) => {
                    let mut now = seen(&timeline);
                    // Un slide nul est un no-op pour lopération : loracle ne
                    // lui demande pas de voisins quun clip seul na pas.
                    if let Op::Slide(delta) = op
                        && delta.num() != 0
                    {
                        now = slid_neighbours((&before, &now), (track, &whole), delta)?;
                        prop_assert_eq!(measure(&timeline, track)?, measured, "la piste garde sa durée");
                    }
                    prop_assert_eq!(&now, &op.expected(&before, &whole)?);
                }
                Err(error) if op.refusal_fits(&error) => {
                    prop_assert_eq!(seen(&timeline), before, "rien d'écrit sur refus");
                }
                Err(other) => return Err(TestCaseError::fail(other.to_string())),
            }
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
        }
    }
}
