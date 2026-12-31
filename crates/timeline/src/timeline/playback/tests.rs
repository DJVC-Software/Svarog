//! Ce qu'activer et changer la vitesse écrivent, ce qu'ils refusent, et
//! ce qu'un refus laisse derrière lui.

use crate::error::GridError;
use crate::frame_rate::FrameRate;
use crate::ids::TrackId;
use crate::range::TimeRange;
use crate::timeline::LinkGroup;
use crate::timeline::tests::{placed, seconds, seconds_at, timeline};
use crate::track::{Track, TrackKind};
use crate::transition::TransitionKind;

use super::*;

type TestResult = Result<(), Error>;

fn fade(num: i64, den: u32) -> Result<Transition, Error> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(num, den)?,
    })
}

fn ratio(num: i64, den: u32) -> Result<Ratio, Error> {
    Ratio::new(num, den)
}

fn track_of(timeline: &Timeline, id: TrackId) -> Result<&Track, Error> {
    timeline.track(id).ok_or(Error::UnknownTrack { track: id })
}

/// Les clips de la piste, dans l'ordre de la piste.
fn clips_of(timeline: &Timeline, id: TrackId) -> Result<Vec<Clip>, Error> {
    Ok(track_of(timeline, id)?.clips().values().cloned().collect())
}

/// `[start, end)` en secondes entières.
fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
    TimeRange::between(seconds(start)?, seconds(end)?)
}

/// `[0, 2)`, `[2, 5)`, `[5, 6)` bout à bout, un fondu d'une demi-seconde
/// sur la coupe en 2 s et d'un quart sur celle en 5 s.
fn row(timeline: &mut Timeline) -> Result<(TrackId, [Clip; 3]), Error> {
    let (track, first) = placed(timeline, 0, 2)?;
    let middle = seconds_at(timeline, 2, 3)?;
    let last = seconds_at(timeline, 5, 1)?;
    timeline.add_clip(track, middle.clone())?;
    timeline.add_clip(track, last.clone())?;
    let faded = timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?;
    faded.set_transition(seconds(2)?, fade(1, 2)?)?;
    faded.set_transition(seconds(5)?, fade(1, 4)?)?;
    Ok((track, [first, middle, last]))
}

#[test]
fn set_speed_keeps_the_position_and_the_source_and_moves_the_end_alone() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last]) = row(&mut timeline)?;
    let retimed = timeline.set_speed(middle.id, ratio(3, 1)?)?;
    let clips = clips_of(&timeline, track)?;
    assert_eq!(
        clips[1],
        Clip {
            speed: ratio(3, 1)?,
            ..middle
        },
        "même position, même source : trois secondes de source jouées en une"
    );
    assert_eq!(clips[1].timeline_range()?, span(2, 3)?);
    assert_eq!(
        [clips[0].clone(), clips[2].clone()],
        [first, last],
        "les voisins restent"
    );
    assert_eq!(retimed.speed, Ratio::default(), "la vitesse d'avant");
    timeline.check_invariants()
}

#[test]
fn set_speed_drops_the_fade_of_the_cut_the_end_leaves_and_keeps_the_start_one() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _]) = row(&mut timeline)?;
    let retimed = timeline.set_speed(middle.id, ratio(3, 1)?)?;
    let faded = track_of(&timeline, track)?;
    assert_eq!(
        faded.transition_at(seconds(2)?),
        Some(&fade(1, 2)?),
        "la coupe du début reste, et son fondu tient dans une seconde"
    );
    assert_eq!(
        faded.transition_at(seconds(5)?),
        None,
        "la fin a quitté la coupe en 5 s, un trou l'a remplacée"
    );
    assert_eq!(
        retimed.dropped,
        Some((seconds(5)?, fade(1, 4)?)),
        "le fondu parti est rendu, sur sa coupe"
    );
    timeline.check_invariants()
}

#[test]
fn set_speed_refuses_a_start_fade_that_no_longer_fits_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _]) = row(&mut timeline)?;
    timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?
        .set_transition(seconds(2)?, fade(1, 1)?)?;
    let was = track_of(&timeline, track)?.clone();
    assert_eq!(
        timeline.set_speed(middle.id, ratio(5, 1)?),
        Err(Error::TransitionTooLong {
            at: seconds(2)?,
            max: Timecode::new(3, 5)?,
        }),
        "trois cinquièmes de seconde sous un fondu d'une seconde"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn set_speed_refuses_a_neighbour_on_the_way_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, last]) = row(&mut timeline)?;
    let was = track_of(&timeline, track)?.clone();
    let refused = timeline.set_speed(middle.id, ratio(1, 2)?);
    assert_eq!(
        refused,
        Err(Error::Collision {
            clip: middle.id,
            with: last.id,
        }),
        "à demi-vitesse, la fin irait en 8 s, dans le dernier"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn set_speed_refuses_an_end_moved_off_the_frame_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _]) = row(&mut timeline)?;
    let was = track_of(&timeline, track)?.clone();
    assert_eq!(
        timeline.set_speed(middle.id, ratio(2, 1)?),
        Err(GridError::OffFrame {
            at: Timecode::new(-3, 2)?,
            frame: Timecode::new(-38, 25)?,
            rate: FrameRate::FPS_25,
        }
        .into()),
        "trois secondes à vitesse double : la fin recule d'une seconde et demie, 37,5 trames"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn both_refuse_a_locked_track_even_with_nothing_to_write_and_an_unknown_clip() -> TestResult {
    let mut timeline = timeline()?;
    let (track, clip) = placed(&mut timeline, 0, 2)?;
    timeline
        .track_mut(track)
        .ok_or(Error::UnknownTrack { track })?
        .locked = true;
    let locked = Err(Error::TrackLocked { track });
    assert_eq!(timeline.set_enabled(clip.id, false).map(drop), locked);
    assert_eq!(
        timeline.set_enabled(clip.id, true).map(drop),
        locked,
        "déjà actif"
    );
    assert_eq!(timeline.set_speed(clip.id, ratio(2, 1)?).map(drop), locked);
    assert_eq!(
        timeline.set_speed(clip.id, Ratio::default()).map(drop),
        locked,
        "déjà à cette vitesse"
    );
    assert_eq!(clips_of(&timeline, track)?, [clip], "rien n'est écrit");
    let unknown: ClipId = timeline.fresh()?;
    let absent = Err(Error::UnknownClip { clip: unknown });
    assert_eq!(timeline.set_enabled(unknown, false).map(drop), absent);
    assert_eq!(timeline.set_speed(unknown, ratio(2, 1)?).map(drop), absent);
    timeline.check_invariants()
}

#[test]
fn set_enabled_writes_the_flag_alone_and_keeps_both_fades() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last]) = row(&mut timeline)?;
    let was = track_of(&timeline, track)?.transitions().clone();
    assert_eq!(
        timeline.set_enabled(middle.id, false),
        Ok(true),
        "actif avant"
    );
    let disabled = Clip {
        enabled: false,
        ..middle
    };
    assert_eq!(clips_of(&timeline, track)?, [first, disabled, last]);
    assert_eq!(
        track_of(&timeline, track)?.transitions(),
        &was,
        "les deux coupes restent, et leurs fondus"
    );
    assert_eq!(
        timeline.set_enabled(middle.id, false),
        Ok(false),
        "déjà désactivé : l'état d'avant est le même"
    );
    timeline.check_invariants()
}

#[test]
fn neither_reaches_the_other_members_of_a_link_group() -> TestResult {
    let mut timeline = timeline()?;
    let (_, image) = placed(&mut timeline, 0, 2)?;
    let audio = timeline.add_track(TrackKind::Audio, "A")?;
    let sound = seconds_at(&mut timeline, 0, 2)?;
    timeline.add_clip(audio, sound.clone())?;
    let group = timeline.link(&[image.id, sound.id])?;
    timeline.set_enabled(image.id, false)?;
    timeline.set_speed(image.id, ratio(2, 1)?)?;
    assert_eq!(
        clips_of(&timeline, audio)?,
        std::slice::from_ref(&sound),
        "le son reste actif, à sa vitesse, à sa place"
    );
    assert_eq!(
        timeline.link_of(sound.id).map(LinkGroup::id),
        Some(group),
        "et lié à l'image ralentie"
    );
    timeline.check_invariants()
}

#[test]
fn off_the_frame_a_speed_and_its_return_keep_the_end_at_its_distance_from_the_frame() -> TestResult
{
    // L'état qu'un fichier écrit avant SV-266 peut porter : une fin en
    // 101/100 s, entre deux trames, posée par l'écriture interne que la
    // règle ne garde pas, comme la relecture sans règles.
    let mut timeline = timeline()?;
    let track = timeline.add_track(TrackKind::Video, "V")?;
    let mut clip = seconds_at(&mut timeline, 0, 1)?;
    clip.source = TimeRange::new(Timecode::ZERO, Timecode::new(101, 100)?)?;
    timeline.place(track, clip.clone())?;
    assert!(
        matches!(
            timeline.set_speed(clip.id, ratio(101, 100)?),
            Err(Error::Grid(GridError::OffFrame { .. }))
        ),
        "ramener la fin en 1 s, sur la trame, est un écart d'un centième"
    );
    timeline.set_speed(clip.id, ratio(101, 105)?)?;
    assert_eq!(
        clips_of(&timeline, track)?[0].timeline_range()?.end(),
        Timecode::new(105, 100)?,
        "allongée d'une trame, la fin reste hors trame"
    );
    timeline.set_speed(clip.id, Ratio::default())?;
    assert_eq!(
        clips_of(&timeline, track)?,
        [clip],
        "le retour passe, et rend la fin d'avant"
    );
    timeline.check_invariants()
}
