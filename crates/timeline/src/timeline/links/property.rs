//! La propriété des liens, tenue sous `proptest` : après toute séquence de
//! liens, déliens, scissions, déplacements, rognages, glissements et
//! retraits tirés au sort, chaque groupe a au moins deux membres, chacun
//! posé sur une piste à lui — relu sur les pistes, jamais dans l'index —,
//! chaque membre retrouve son groupe, les invariants passent, et un refus
//! n'a rien écrit.
//!
//! Mille cas, chacun trois pistes d'un à quatre clips du même média et un
//! à douze gestes : des milliers de gestes sur des pistes petites, où les
//! liens, les voisins, les bornes du média et les verrous se rencontrent
//! souvent.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::links::tests::media;
use crate::timeline::tests::frame_ticks;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::timeline::{LinkGroup, Move, Timeline, Trim, TrimMode};
use crate::track::TrackKind;
use crate::trim::Edge;

/// Un clip par `(écart avant lui, début de sa source, secondes de source,
/// vitesse)`.
type Spans = Vec<(i64, i64, i64, (i64, u32))>;

/// Un clip tiré au sort : par rang de piste et rang sur la piste.
type Pick = (usize, usize);

/// Un geste tiré au sort, les instants et les écarts au tick de 48 kHz.
#[derive(Debug, Clone, Copy)]
enum Draw {
    Link([Pick; 3], bool),
    Unlink(Pick),
    Split(usize, i64),
    Move(Pick, usize, i64),
    Trim(Pick, Edge, i64, bool),
    Slip(Pick, i64),
    Remove(Pick),
    RippleDelete(Pick),
    Lock(usize, bool),
}

/// Quatre vitesses dont deux fractionnaires, toutes telles qu'un clip
/// d'un nombre entier de secondes de source finisse sur la trame
/// (`property/draws.rs`, SV-266) : il faut `num | 25 · den`.
fn speed() -> impl Strategy<Value = (i64, u32)> {
    prop::sample::select(vec![(1, 1), (1, 2), (5, 2), (5, 4)])
}

fn spans() -> impl Strategy<Value = Spans> {
    prop::collection::vec((0..=2i64, 0..=2i64, 1..=3i64, speed()), 1..5)
}

fn pick() -> impl Strategy<Value = Pick> {
    (0..3usize, 0..5usize)
}

fn draw() -> impl Strategy<Value = Draw> {
    // Sur la trame (SV-266).
    let delta = || (-2 * 25..=2 * 25i64).prop_map(frame_ticks);
    let edge = || prop::sample::select(vec![Edge::In, Edge::Out]);
    prop_oneof![
        3 => ([pick(), pick(), pick()], any::<bool>())
            .prop_map(|(picks, trio)| Draw::Link(picks, trio)),
        1 => pick().prop_map(Draw::Unlink),
        2 => (0..3usize, (0..12 * 25i64).prop_map(frame_ticks))
            .prop_map(|(track, ticks)| Draw::Split(track, ticks)),
        2 => (pick(), 0..3usize, (0..12 * 25i64).prop_map(frame_ticks))
            .prop_map(|(pick, to, ticks)| Draw::Move(pick, to, ticks)),
        2 => (pick(), edge(), delta(), any::<bool>())
            .prop_map(|(pick, edge, ticks, ripple)| Draw::Trim(pick, edge, ticks, ripple)),
        2 => (pick(), delta()).prop_map(|(pick, ticks)| Draw::Slip(pick, ticks)),
        1 => pick().prop_map(Draw::Remove),
        1 => pick().prop_map(Draw::RippleDelete),
        1 => (0..3usize, any::<bool>()).prop_map(|(track, locked)| Draw::Lock(track, locked)),
    ]
}

/// Pose les clips bout à bout sur une piste neuve, tous de `media`.
fn build(timeline: &mut Timeline, media: &MediaRef, spans: &Spans) -> Result<TrackId, Error> {
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut position = seconds(0)?;
    for &(gap, start, seconds, (num, den)) in spans {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.media = media.id;
        clip.source = TimeRange::new(Timecode::new(start, 1)?, clip.source.duration())?;
        clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
        clip.speed = Ratio::new(num, den)?;
        timeline.add_clip(track, clip.clone())?;
        position = clip.timeline_range()?.end();
    }
    Ok(track)
}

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

fn groups(timeline: &Timeline) -> Vec<LinkGroup> {
    timeline.link_groups().cloned().collect()
}

/// Le clip que `pick` désigne, s'il y en a un sur la piste.
fn picked(timeline: &Timeline, tracks: &[TrackId; 3], pick: Pick) -> Option<Clip> {
    let clips = timeline.track(tracks[pick.0 % 3])?.clips();
    clips.values().nth(pick.1 % clips.len().max(1)).cloned()
}

fn ticks(ticks: i64) -> Result<Timecode, Error> {
    Timecode::new(ticks, 48_000)
}

/// Ce que le geste a rendu : tout refus est prévu par une règle et laisse
/// la timeline telle quelle, ce que l'appelant vérifie.
type Played = Result<(), Error>;

/// Joue `draw` ; `Err` si le tirage lui-même ne se construit pas.
fn play(
    timeline: &mut Timeline,
    tracks: &[TrackId; 3],
    media: &MediaRef,
    draw: Draw,
) -> Result<Played, Error> {
    let clip = |pick| picked(timeline, tracks, pick).map(|clip| clip.id);
    let played = match draw {
        Draw::Link(picks, trio) => {
            let ids: Vec<ClipId> = picks[..if trio { 3 } else { 2 }]
                .iter()
                .filter_map(|&pick| clip(pick))
                .collect();
            timeline.link(&ids).map(drop)
        }
        Draw::Unlink(pick) => clip(pick).map_or(Ok(()), |id| timeline.unlink(id)),
        Draw::Remove(pick) => {
            clip(pick).map(|id| timeline.remove_clip(id));
            Ok(())
        }
        Draw::RippleDelete(pick) => {
            let track = tracks[pick.0 % 3];
            clip(pick).map_or(Ok(()), |id| timeline.ripple_delete(track, id).map(drop))
        }
        Draw::Lock(track, locked) => {
            if let Some(track) = timeline.track_mut(tracks[track]) {
                track.locked = locked;
            }
            Ok(())
        }
        edit => return play_edit(timeline, tracks, media, edit),
    };
    Ok(played)
}

/// Joue un geste de montage — scission, déplacement, rognage, glissement.
fn play_edit(
    timeline: &mut Timeline,
    tracks: &[TrackId; 3],
    media: &MediaRef,
    draw: Draw,
) -> Result<Played, Error> {
    let clip = |pick| picked(timeline, tracks, pick).map(|clip| clip.id);
    Ok(match draw {
        Draw::Split(track, at) => timeline.split(tracks[track], ticks(at)?).map(drop),
        Draw::Move(pick, to, at) => {
            let to = Move {
                track: tracks[to],
                at: ticks(at)?,
            };
            clip(pick).map_or(Ok(()), |id| timeline.move_clip(id, to, media))
        }
        Draw::Trim(pick, edge, delta, ripple) => {
            let mode = if ripple {
                TrimMode::Ripple
            } else {
                TrimMode::Plain
            };
            let trim = Trim {
                edge,
                delta: ticks(delta)?,
                mode,
            };
            clip(pick).map_or(Ok(()), |id| timeline.trim(id, trim, media))
        }
        Draw::Slip(pick, delta) => {
            clip(pick).map_or(Ok(()), |id| timeline.slip(id, ticks(delta)?, media))
        }
        // Les autres gestes sont ceux de `play`, qui ne passe que ceux-ci.
        Draw::Link(..)
        | Draw::Unlink(_)
        | Draw::Remove(_)
        | Draw::RippleDelete(_)
        | Draw::Lock(..) => Ok(()),
    })
}

/// Chaque groupe a au moins deux membres, tous posés, chacun sur une
/// piste à lui, et chaque membre retrouve son groupe : relu sur les
/// pistes, sans l'index ni `check_invariants`.
fn check_groups(timeline: &Timeline, seen: &Seen) -> Result<(), TestCaseError> {
    let mut linked = BTreeSet::new();
    for group in timeline.link_groups() {
        prop_assert!(group.members().len() >= 2, "{group:?} : un membre seul");
        let mut tracks = BTreeSet::new();
        for &member in group.members() {
            let Some(&(track, _)) = seen.get(&member) else {
                return Err(TestCaseError::fail(format!("{member:?} lié mais absent")));
            };
            prop_assert!(
                tracks.insert(track),
                "{group:?} : deux membres sur {track:?}"
            );
            prop_assert!(linked.insert(member), "{member:?} dans deux groupes");
            prop_assert_eq!(
                timeline.link_of(member).map(LinkGroup::id),
                Some(group.id())
            );
        }
    }
    for &id in seen.keys() {
        if !linked.contains(&id) {
            prop_assert!(timeline.link_of(id).is_none(), "{id:?} lié sans groupe");
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn links_keep_every_member_placed_on_its_own_track_after_any_sequence(
        spans in [spans(), spans(), spans()],
        draws in prop::collection::vec(draw(), 1..=12),
    ) {
        let mut timeline = timeline()?;
        let media = media(timeline.fresh()?, 6)?;
        let tracks = [
            build(&mut timeline, &media, &spans[0])?,
            build(&mut timeline, &media, &spans[1])?,
            build(&mut timeline, &media, &spans[2])?,
        ];
        for draw in draws {
            let (before, linked) = (seen(&timeline), groups(&timeline));
            if play(&mut timeline, &tracks, &media, draw)?.is_err() {
                prop_assert_eq!(seen(&timeline), before, "rien d'écrit sur refus");
                prop_assert_eq!(groups(&timeline), linked, "ni aux groupes");
            }
            prop_assert_eq!(timeline.check_invariants(), Ok(()));
            check_groups(&timeline, &seen(&timeline))?;
        }
    }
}
