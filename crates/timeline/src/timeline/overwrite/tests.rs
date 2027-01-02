//! Les tests de l'écrasement sur une piste de trois clips : les voisins
//! rognés, ce qui est recouvert retiré, les transitions, la scission, les
//! refus. La propriété est dans `oracle`.

use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timeline::tests::{placed, seconds_at, timeline};
use crate::track::Track;
use crate::transition::{Transition, TransitionKind};

use super::*;

type TestResult = Result<(), Error>;

pub(super) fn track_of(timeline: &Timeline, id: TrackId) -> Result<&Track, Error> {
    timeline.track(id).ok_or(Error::UnknownTrack { track: id })
}

/// Les clips de la piste, par instant de début.
fn clips_of(timeline: &Timeline, track: TrackId) -> Result<Vec<Clip>, Error> {
    let clips = track_of(timeline, track)?.clips().values();
    Ok(clips.cloned().collect())
}

fn fade(num: i64, den: u32) -> Result<Transition, Error> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(num, den)?,
    })
}

/// `[0, 2)`, `[2, 4)`, `[4, 6)` : trois clips adjacents de deux secondes.
fn three(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3]), Error> {
    let (track, first) = placed(timeline, 0, 2)?;
    let second = seconds_at(timeline, 2, 2)?;
    let third = seconds_at(timeline, 4, 2)?;
    timeline.add_clip(track, second.clone())?;
    timeline.add_clip(track, third.clone())?;
    Ok((track, [first, second, third]))
}

fn span(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Error> {
    TimeRange::new(
        Timecode::new(start.0, start.1)?,
        Timecode::new(duration.0, duration.1)?,
    )
}

#[test]
fn overwrite_inside_the_timeline_trims_both_neighbours_to_the_frame_and_moves_nothing() -> TestResult
{
    // `[0, 2)` à vitesse 1, deux secondes et demie de source à 5/4 posées
    // en 2 s — `[2, 4)` —, `[4, 6)` ; écrasés de 1 s à 52/25 s, deux
    // trames après la coupe : le premier perd une seconde de source, le
    // second un dixième, le troisième rien, et rien ne bouge.
    //
    // Deux trames et non deux échantillons : une borne de clip est un
    // multiple de la trame (SV-266), et la précision que ce test mesurait
    // au 48 kHz n'est plus représentable.
    let mut timeline = timeline()?;
    let (track, [first, mut fast, third]) = three(&mut timeline)?;
    assert_eq!(timeline.remove_clip(fast.id), Some(fast.clone()));
    fast.speed = Ratio::new(5, 4)?;
    fast.source = span((0, 1), (5, 2))?;
    timeline.add_clip(track, fast.clone())?;
    let (at, end) = (Timecode::new(1, 1)?, Timecode::new(52, 25)?);
    let mut written = seconds_at(&mut timeline, 1, 1)?;
    written.source = TimeRange::between(Timecode::new(0, 1)?, end.checked_sub(at)?)?;
    assert_eq!(timeline.overwrite(track, at, written.clone())?, written.id);
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips.len(), 4);
    assert_eq!(clips[0].id, first.id);
    assert_eq!(clips[0].source, span((0, 1), (1, 1))?, "rogné par la fin");
    assert_eq!(clips[1], written, "posé en `at`");
    assert_eq!(clips[2].id, fast.id);
    assert_eq!(clips[2].source, span((1, 10), (12, 5))?, "par le début");
    assert_eq!(clips[2].position, end, "sans bouger");
    assert_eq!(clips[3], third, "hors de l'intervalle");
    assert_eq!(timeline.duration(), Timecode::new(6, 1)?, "inchangée");
    assert_eq!(timeline.remove_clip(written.id), Some(written), "indexé");
    assert_eq!(timeline.remove_clip(fast.id), Some(clips[2].clone()));
    timeline.check_invariants()
}

#[test]
fn overwrite_removes_the_clips_it_covers_entirely_with_their_transitions() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, second, third]) = three(&mut timeline)?;
    let fourth = seconds_at(&mut timeline, 6, 2)?;
    timeline.add_clip(track, fourth.clone())?;
    let cut = |num| Timecode::new(num, 1);
    let read = timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?;
    for at in [2, 4, 6] {
        read.set_transition(cut(at)?, fade(1, 2)?)?;
    }
    let written = seconds_at(&mut timeline, 0, 4)?;
    timeline.overwrite(track, cut(2)?, written)?;
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips.len(), 3);
    assert_eq!(
        (clips[0].clone(), clips[2].clone()),
        (first, fourth),
        "voisins entiers"
    );
    assert_eq!(clips[1].timeline_range()?, span((2, 1), (4, 1))?);
    assert_eq!(timeline.remove_clip(second.id), None, "oublié de l'index");
    assert_eq!(timeline.remove_clip(third.id), None);
    let read = track_of(&timeline, track)?;
    for at in [2, 4, 6] {
        assert_eq!(read.transition_at(cut(at)?), None, "en {at}");
    }
    timeline.check_invariants()
}

#[test]
fn overwrite_keeps_a_transition_on_the_cut_that_stays_if_it_still_fits() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, second, _]) = three(&mut timeline)?;
    let (cut, kept) = (Timecode::new(2, 1)?, fade(1, 1)?);
    timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?
        .set_transition(cut, kept.clone())?;
    let written = seconds_at(&mut timeline, 0, 1)?;
    let at = Timecode::new(3, 1)?;
    timeline.overwrite(track, at, written)?;
    let read = track_of(&timeline, track)?;
    assert_eq!(read.transition_at(cut), Some(&kept), "[2, 3) le tient");
    assert_eq!(read.transition_at(at), None, "coupe nouvelle");
    let shorter = seconds_at(&mut timeline, 0, 1)?;
    let refused = timeline.overwrite(track, Timecode::new(12, 5)?, shorter.clone());
    assert_eq!(
        refused,
        Err(Error::TransitionTooLong {
            at: cut,
            max: Timecode::new(2, 5)?,
        }),
        "[2, 12/5) ne le tiendrait plus"
    );
    let read = track_of(&timeline, track)?;
    assert_eq!(read.transition_at(cut), Some(&kept), "rien n'est écrit");
    assert_eq!(read.clip_at(cut).map(|clip| clip.id), Some(second.id));
    assert_eq!(timeline.remove_clip(shorter.id), None);
    timeline.check_invariants()
}

#[test]
fn overwrite_inside_a_clip_splits_it_and_names_the_part_after() -> TestResult {
    let mut timeline = timeline()?;
    let (track, whole) = placed(&mut timeline, 0, 6)?;
    let written = seconds_at(&mut timeline, 0, 2)?;
    timeline.overwrite(track, Timecode::new(2, 1)?, written.clone())?;
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips.len(), 3);
    assert_eq!(clips[0].id, whole.id);
    assert_eq!(clips[0].source, span((0, 1), (2, 1))?);
    assert_eq!(clips[1].id, written.id);
    assert_eq!(clips[2].source, span((4, 1), (2, 1))?);
    assert_eq!(clips[2].position, Timecode::new(4, 1)?);
    assert_ne!(clips[2].id, whole.id, "le reste d'après est neuf");
    assert_eq!(
        timeline.remove_clip(clips[2].id),
        Some(clips[2].clone()),
        "indexé"
    );
    assert_eq!(timeline.duration(), Timecode::new(4, 1)?);
    timeline.check_invariants()
}

#[test]
fn overwrite_refuses_a_locked_or_unknown_track_and_a_placed_identifier() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, second, third]) = three(&mut timeline)?;
    let lock = |timeline: &mut Timeline, locked| -> TestResult {
        timeline
            .track_mut(track)
            .ok_or(Error::UnknownTrack { track })?
            .locked = locked;
        Ok(())
    };
    lock(&mut timeline, true)?;
    let written = seconds_at(&mut timeline, 0, 1)?;
    let at = Timecode::new(1, 1)?;
    let refused = timeline.overwrite(track, at, written.clone());
    assert_eq!(refused, Err(Error::TrackLocked { track }));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("piste TrackId(0) verrouillée".to_owned())
    );
    lock(&mut timeline, false)?;
    let unknown: TrackId = timeline.fresh()?;
    let refused = timeline.overwrite(unknown, at, written.clone());
    assert_eq!(refused, Err(Error::UnknownTrack { track: unknown }));
    let mut twin = written.clone();
    twin.id = second.id;
    let refused = timeline.overwrite(track, at, twin);
    assert_eq!(refused, Err(Error::DuplicateClip { id: second.id }));
    let kept = clips_of(&timeline, track)?;
    assert_eq!(kept, [first, second, third], "rien n'est écrit");
    assert_eq!(timeline.remove_clip(written.id), None);
    timeline.check_invariants()
}

#[test]
fn an_overwrite_whose_fades_do_not_fit_the_clip_trims_no_neighbour() -> TestResult {
    let mut timeline = timeline()?;
    let (track, before) = three(&mut timeline)?;
    let mut long = seconds_at(&mut timeline, 0, 1)?;
    long.fade_out = Timecode::new(3, 2)?;
    let refused = timeline.overwrite(track, Timecode::new(1, 1)?, long);
    assert!(
        matches!(refused, Err(Error::FadesTooLong { .. })),
        "{refused:?}"
    );
    assert_eq!(clips_of(&timeline, track)?, before);
    timeline.check_invariants()
}
