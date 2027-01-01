use crate::error::{Error, NestError};
use crate::frame_rate::FrameRate;
use crate::ids::{ClipId, MediaId, TrackId};
use crate::media_ref::MediaRef;
use crate::nest::Nest;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::track::TrackKind;
use crate::transition::{Transition, TransitionKind};

type TestResult = Result<(), Error>;

/// V1 `[2, 4)`, V2 `[3, 6)` et A1 `[2, 5)` : un clip par piste.
struct Montage {
    timeline: Timeline,
    tracks: [TrackId; 3],
    clips: [ClipId; 3],
}

fn montage() -> Result<Montage, Error> {
    let mut timeline = timeline()?;
    let v1 = timeline.add_track(TrackKind::Video, "V1")?;
    let v2 = timeline.add_track(TrackKind::Video, "V2")?;
    let a1 = timeline.add_track(TrackKind::Audio, "A1")?;
    let mut clips = [None; 3];
    for (rank, (track, at, length)) in [(v1, 2, 2), (v2, 3, 3), (a1, 2, 3)].into_iter().enumerate()
    {
        let clip = seconds_at(&mut timeline, at, length)?;
        clips[rank] = Some(clip.id);
        timeline.add_clip(track, clip)?;
    }
    let clips = clips.map(|clip| clip.unwrap_or_else(|| unreachable!()));
    Ok(Montage {
        timeline,
        tracks: [v1, v2, a1],
        clips,
    })
}

/// Le bloc de `clips` posé sous un média neuf ; son identifiant et son
/// contenu.
fn nested(timeline: &mut Timeline, clips: &[ClipId]) -> Result<(ClipId, Nest), Error> {
    let plan = timeline.nest_plan(clips)?;
    let media: MediaId = timeline.fresh()?;
    let reference: MediaRef = plan.nest().media_ref(media, FrameRate::FPS_25);
    let block = timeline.nest(&plan, &reference)?;
    Ok((block, plan.nest().clone()))
}

/// Les `(piste, début, durée de source)` de chaque clip, piste par piste.
fn layout(timeline: &Timeline) -> Vec<(TrackId, Timecode, Timecode)> {
    let clips = timeline.tracks().iter().flat_map(|track| {
        let id = track.id();
        track
            .clips()
            .values()
            .map(move |clip| (id, clip.position, clip.source.duration()))
    });
    clips.collect()
}

#[test]
fn a_selection_across_tracks_becomes_one_block_on_the_lowest_video_track() -> TestResult {
    let Montage {
        mut timeline,
        tracks: [v1, v2, a1],
        clips,
    } = montage()?;
    let (block, nest) = nested(&mut timeline, &clips)?;
    assert_eq!(layout(&timeline), [(v1, seconds(2)?, seconds(4)?)]);
    assert_eq!(timeline.clip(block).map(|(track, _)| track), Some(v1));
    let inner: Vec<(TrackId, Timecode)> = nest
        .tracks()
        .iter()
        .flat_map(|track| {
            track
                .clips()
                .values()
                .map(|clip| (track.id(), clip.position))
        })
        .collect();
    assert_eq!(
        inner,
        [(v1, seconds(0)?), (v2, seconds(1)?), (a1, seconds(0)?)]
    );
    assert_eq!(nest.duration(), seconds(4)?);
    timeline.check_invariants()
}

#[test]
fn a_clip_left_under_the_place_of_the_block_refuses_it() -> TestResult {
    let Montage {
        mut timeline,
        tracks: [v1, _, _],
        clips: [first, over, _],
    } = montage()?;
    let left = seconds_at(&mut timeline, 4, 1)?;
    let left_id = left.id;
    timeline.add_clip(v1, left)?;
    let refused = timeline.nest_plan(&[first, over]);
    assert_eq!(
        refused,
        Err(Error::Overlap {
            track: v1,
            a: left_id,
            b: first
        })
    );
    Ok(())
}

#[test]
fn a_link_group_cut_by_the_selection_is_refused() -> TestResult {
    let Montage {
        mut timeline,
        clips: [first, _, sound],
        ..
    } = montage()?;
    let group = timeline.link(&[first, sound])?;
    let refused = timeline.nest_plan(&[first]);
    assert_eq!(
        refused,
        Err(NestError::SplitsLink { clip: first, group }.into())
    );
    let (block, _) = nested(&mut timeline, &[first, sound])?;
    assert_eq!(
        timeline.link_of(block),
        None,
        "le groupe entier part avec ses clips"
    );
    timeline.check_invariants()
}

#[test]
fn a_clip_whose_cut_carries_a_transition_is_refused() -> TestResult {
    let Montage {
        mut timeline,
        tracks: [v1, _, _],
        clips: [first, _, _],
    } = montage()?;
    let next = seconds_at(&mut timeline, 4, 2)?;
    timeline.add_clip(v1, next)?;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(v1)
        .ok_or(Error::UnknownTrack { track: v1 })?
        .set_transition(seconds(4)?, fade)?;
    let refused = timeline.nest_plan(&[first]);
    assert_eq!(refused, Err(NestError::Transition { clip: first }.into()));
    Ok(())
}

#[test]
fn a_selection_without_a_video_clip_has_no_picture() -> TestResult {
    let Montage {
        timeline,
        clips: [_, _, sound],
        ..
    } = montage()?;
    assert_eq!(
        timeline.nest_plan(&[sound]),
        Err(NestError::NoPicture.into())
    );
    assert_eq!(timeline.nest_plan(&[]), Err(NestError::Empty.into()));
    Ok(())
}

#[test]
fn a_plan_that_no_longer_matches_is_refused_and_writes_nothing() -> TestResult {
    let Montage {
        mut timeline,
        tracks: [v1, _, _],
        clips: [first, over, _],
    } = montage()?;
    let plan = timeline.nest_plan(&[first, over])?;
    let mut moved = timeline
        .remove_clip(over)
        .ok_or(Error::UnknownClip { clip: over })?;
    moved.position = seconds(10)?;
    timeline.add_clip(v1, moved)?;
    let before = layout(&timeline);
    let media: MediaId = timeline.fresh()?;
    let reference = plan.nest().media_ref(media, FrameRate::FPS_25);
    assert_eq!(
        timeline.nest(&plan, &reference),
        Err(NestError::Stale.into())
    );
    assert_eq!(layout(&timeline), before);
    Ok(())
}

#[test]
fn unnesting_puts_each_clip_back_on_its_track_at_its_place() -> TestResult {
    let Montage {
        mut timeline,
        clips,
        ..
    } = montage()?;
    let before = layout(&timeline);
    let (block, nest) = nested(&mut timeline, &clips)?;
    let back = timeline.unnest(block, &nest)?;
    assert_eq!(layout(&timeline), before);
    assert_eq!(back.len(), 3);
    assert!(
        back.iter().all(|id| !clips.contains(id)),
        "des identifiants neufs"
    );
    timeline.check_invariants()
}

#[test]
fn unnesting_a_cut_block_gives_back_only_what_it_shows() -> TestResult {
    let Montage {
        mut timeline,
        tracks: [v1, v2, a1],
        clips,
    } = montage()?;
    let (block, nest) = nested(&mut timeline, &clips)?;
    let (left, right) = timeline.split(v1, seconds(4)?)?;
    assert_eq!(left, block);
    timeline.unnest(right, &nest)?;
    let shown = layout(&timeline);
    assert_eq!(
        shown,
        [
            (v1, seconds(2)?, seconds(2)?),
            (v2, seconds(4)?, seconds(2)?),
            (a1, seconds(4)?, seconds(1)?),
        ],
        "la moitié gauche du bloc, puis ce que la droite montrait, coupé à 4 s"
    );
    timeline.check_invariants()
}

#[test]
fn unnesting_refuses_a_track_of_origin_that_is_gone() -> TestResult {
    let Montage {
        mut timeline,
        tracks: [_, v2, _],
        clips,
    } = montage()?;
    let (block, nest) = nested(&mut timeline, &clips)?;
    timeline.remove_track(v2);
    let before = layout(&timeline);
    assert_eq!(
        timeline.unnest(block, &nest),
        Err(Error::UnknownTrack { track: v2 })
    );
    assert_eq!(layout(&timeline), before, "rien n'est écrit");
    Ok(())
}
