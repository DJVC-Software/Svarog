//! Les tests des liens — lier, délier, quitter — et la paire vidéo-audio
//! que `propagation` scinde, déplace, rogne et glisse.

use crate::clip::Clip;
use crate::ids::{ClipId, MediaId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::timeline::tests::{seconds, seconds_at, timeline};
use crate::track::{Track, TrackKind};

use super::*;

mod bounded;
mod propagation;

type TestResult = Result<(), Error>;

/// Une piste vidéo et une piste audio, un clip `[1, 5)` sur chacune —
/// source `[1, 5)` du même média de huit secondes, avec du son —, les
/// deux liés.
pub(super) struct Pair {
    pub(super) video: TrackId,
    pub(super) audio: TrackId,
    pub(super) image: Clip,
    pub(super) sound: Clip,
    pub(super) media: MediaRef,
    pub(super) group: LinkGroupId,
}

/// Le média `id`, sonore, de `duration` secondes.
pub(super) fn media(id: MediaId, duration: i64) -> Result<MediaRef, Error> {
    Ok(MediaRef {
        id,
        duration: seconds(duration)?,
        has_video: true,
        audio_channels: 2,
        frame_rate: None,
    })
}

/// `[start, end)` en secondes entières.
pub(super) fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
    TimeRange::between(seconds(start)?, seconds(end)?)
}

/// Clip de `media` jouant `source` à `at` secondes.
pub(super) fn clip_of(
    timeline: &mut Timeline,
    media: MediaId,
    source: TimeRange,
    at: i64,
) -> Result<Clip, Error> {
    let mut clip = seconds_at(timeline, at, 1)?;
    clip.media = media;
    clip.source = source;
    Ok(clip)
}

pub(super) fn pair(timeline: &mut Timeline) -> Result<Pair, Error> {
    let media = media(timeline.fresh()?, 8)?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let image = clip_of(timeline, media.id, span(1, 5)?, 1)?;
    let sound = clip_of(timeline, media.id, span(1, 5)?, 1)?;
    timeline.add_clip(video, image.clone())?;
    timeline.add_clip(audio, sound.clone())?;
    let group = timeline.link(&[image.id, sound.id])?;
    Ok(Pair {
        video,
        audio,
        image,
        sound,
        media,
        group,
    })
}

pub(super) fn track_of(timeline: &Timeline, id: TrackId) -> Result<&Track, Error> {
    timeline.track(id).ok_or(Error::UnknownTrack { track: id })
}

pub(super) fn lock(timeline: &mut Timeline, id: TrackId, locked: bool) -> TestResult {
    timeline
        .track_mut(id)
        .ok_or(Error::UnknownTrack { track: id })?
        .locked = locked;
    Ok(())
}

/// Intervalles des clips de la piste, dans l'ordre de l'index.
pub(super) fn spans(timeline: &Timeline, id: TrackId) -> Result<Vec<TimeRange>, Error> {
    track_of(timeline, id)?
        .clips()
        .values()
        .map(Clip::timeline_range)
        .collect()
}

/// Les membres du groupe de `clip`, s'il en a un.
pub(super) fn members(timeline: &Timeline, clip: ClipId) -> Option<Vec<ClipId>> {
    timeline
        .link_of(clip)
        .map(|group| group.members().iter().copied().collect())
}

/// Le refus de `member`, tel qu'une opération sur un autre membre le rend.
pub(super) fn failed(member: ClipId, source: Error) -> Error {
    LinkError::LinkFailed {
        member,
        source: Box::new(source),
    }
    .into()
}

/// Tout ce qu'une opération refusée doit laisser tel quel : les pistes,
/// les groupes, et l'index par identifiant relu tel quel.
pub(super) fn state(timeline: &Timeline) -> (Vec<Track>, Vec<LinkGroup>, Vec<(ClipId, TrackId)>) {
    (
        timeline.tracks().to_vec(),
        timeline.link_groups().cloned().collect(),
        timeline
            .index
            .entries()
            .map(|(id, placement)| (id, placement.track))
            .collect(),
    )
}

#[test]
fn link_groups_clips_of_different_tracks_and_reads_back_by_any_member() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        image,
        sound,
        group,
        ..
    } = pair(&mut timeline)?;
    assert_eq!(members(&timeline, image.id), Some(vec![image.id, sound.id]));
    assert_eq!(members(&timeline, sound.id), Some(vec![image.id, sound.id]));
    assert_eq!(timeline.link_of(image.id).map(LinkGroup::id), Some(group));
    let groups: Vec<LinkGroupId> = timeline.link_groups().map(LinkGroup::id).collect();
    assert_eq!(groups, [group]);
    let unlinked = seconds_at(&mut timeline, 6, 1)?;
    assert_eq!(members(&timeline, unlinked.id), None);
    timeline.check_invariants()
}

#[test]
fn link_refuses_a_lone_clip_and_an_unknown_one() -> TestResult {
    let mut timeline = timeline()?;
    let Pair { video, media, .. } = pair(&mut timeline)?;
    let alone = clip_of(&mut timeline, media.id, span(0, 1)?, 6)?;
    timeline.add_clip(video, alone.clone())?;
    let was = state(&timeline);
    let refused = timeline.link(&[alone.id, alone.id]);
    assert_eq!(
        refused,
        Err(LinkError::TooFewMembers { found: 1 }.into()),
        "un identifiant répété compte pour un membre"
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("lien de 1 clip(s) : au moins deux".to_owned())
    );
    let unknown: ClipId = timeline.fresh()?;
    assert_eq!(
        timeline.link(&[alone.id, unknown]),
        Err(Error::UnknownClip { clip: unknown })
    );
    assert_eq!(state(&timeline), was, "rien n'est écrit sur refus");
    timeline.check_invariants()
}

#[test]
fn link_refuses_a_clip_already_linked_and_two_clips_of_one_track() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        sound,
        group,
        media,
        ..
    } = pair(&mut timeline)?;
    let alone = clip_of(&mut timeline, media.id, span(0, 1)?, 6)?;
    let second = clip_of(&mut timeline, media.id, span(0, 1)?, 7)?;
    timeline.add_clip(video, alone.clone())?;
    timeline.add_clip(video, second.clone())?;
    let was = state(&timeline);
    assert_eq!(
        timeline.link(&[alone.id, sound.id]),
        Err(LinkError::AlreadyLinked {
            clip: sound.id,
            group
        }
        .into())
    );
    let refused = timeline.link(&[second.id, alone.id]);
    assert_eq!(
        refused,
        Err(LinkError::SameTrackLink {
            track: video,
            a: alone.id,
            b: second.id,
        }
        .into())
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err(format!(
            "piste {video:?} : les clips liés {:?} et {:?} la partagent",
            alone.id, second.id
        ))
    );
    assert_eq!(state(&timeline), was, "rien n'est écrit sur refus");
    timeline.check_invariants()
}

#[test]
fn unlink_dissolves_a_pair_keeps_a_trio_as_a_pair_and_refuses_an_unlinked_clip() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        image,
        sound,
        media,
        group,
        ..
    } = pair(&mut timeline)?;
    let other = timeline.add_track(TrackKind::Audio, "A2")?;
    let voice = clip_of(&mut timeline, media.id, span(1, 5)?, 1)?;
    timeline.add_clip(other, voice.clone())?;
    timeline.unlink(image.id)?;
    assert_eq!(members(&timeline, sound.id), None, "seul, le son est délié");
    let refused = timeline.unlink(sound.id);
    assert_eq!(refused, Err(LinkError::NotLinked { clip: sound.id }.into()));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err(format!("clip {:?} non lié", sound.id))
    );
    let trio = timeline.link(&[image.id, sound.id, voice.id])?;
    assert_ne!(trio, group, "un groupe neuf, un identifiant neuf");
    timeline.unlink(voice.id)?;
    assert_eq!(
        members(&timeline, image.id),
        Some(vec![image.id, sound.id]),
        "les deux autres restent liés"
    );
    assert_eq!(timeline.link_of(image.id).map(LinkGroup::id), Some(trio));
    timeline.check_invariants()
}

#[test]
fn removing_a_member_or_its_track_dissolves_a_group_of_two() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        audio,
        image,
        sound,
        ..
    } = pair(&mut timeline)?;
    assert_eq!(timeline.remove_clip(sound.id), Some(sound.clone()));
    assert_eq!(members(&timeline, image.id), None, "l'image reste, déliée");
    assert_eq!(timeline.link_groups().count(), 0);
    timeline.add_clip(audio, sound.clone())?;
    timeline.link(&[image.id, sound.id])?;
    assert!(timeline.remove_track(audio).is_some());
    assert_eq!(members(&timeline, image.id), None, "parti avec sa piste");
    assert_eq!(timeline.link_groups().count(), 0);
    timeline.check_invariants()
}

#[test]
fn ripple_delete_lift_and_extract_make_a_covered_member_leave_and_a_trimmed_one_stay() -> TestResult
{
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        ..
    } = pair(&mut timeline)?;
    timeline.lift(video, span(4, 6)?)?;
    assert_eq!(spans(&timeline, video)?, [span(1, 4)?], "rogné");
    assert_eq!(
        members(&timeline, image.id),
        Some(vec![image.id, sound.id]),
        "rogné, l'image garde son lien"
    );
    timeline.lift(audio, span(0, 6)?)?;
    assert_eq!(members(&timeline, image.id), None, "recouvert, le son part");
    timeline.add_clip(audio, sound.clone())?;
    timeline.link(&[image.id, sound.id])?;
    timeline.ripple_delete(audio, sound.id)?;
    assert_eq!(members(&timeline, image.id), None);
    timeline.add_clip(audio, sound.clone())?;
    timeline.link(&[image.id, sound.id])?;
    timeline.extract(span(0, 6)?)?;
    assert_eq!(timeline.link_groups().count(), 0, "les deux sont partis");
    timeline.check_invariants()
}
