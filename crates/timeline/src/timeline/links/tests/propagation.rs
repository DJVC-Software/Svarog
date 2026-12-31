//! Ce qu'une opération sur un membre fait aux autres : scission et
//! déplacement suivent, d'un bloc, et le refus d'un membre arrive
//! enveloppé, le membre nommé ; slide et insertion ne suivent pas. Le
//! rognage et le glissement, que le média borne, sont dans `bounded`.

use crate::catalog::MediaCatalog;
use crate::timeline::links::tests::{
    Pair, clip_of, failed, lock, members, pair, span, spans, state, track_of,
};
use crate::timeline::tests::{seconds, timeline};
use crate::timeline::{Insertion, Move};
use crate::track::TrackKind;

use super::*;

type TestResult = Result<(), Error>;

/// La paire, le son remplacé par un clip de `source` — relié à l'image
/// dans un groupe neuf.
pub(super) fn pair_with_sound(timeline: &mut Timeline, source: (i64, i64)) -> Result<Pair, Error> {
    let mut pair = pair(timeline)?;
    timeline.remove_clip(pair.sound.id);
    pair.sound = clip_of(timeline, pair.media.id, span(source.0, source.1)?, 1)?;
    timeline.add_clip(pair.audio, pair.sound.clone())?;
    pair.group = timeline.link(&[pair.image.id, pair.sound.id])?;
    Ok(pair)
}

fn to(track: TrackId, at: i64) -> Result<Move, Error> {
    Ok(Move {
        track,
        at: seconds(at)?,
    })
}

/// Le clip qui joue en `at` secondes sur la piste.
pub(super) fn clip_at(timeline: &Timeline, track: TrackId, at: i64) -> Result<Clip, Error> {
    track_of(timeline, track)?
        .clip_at(seconds(at)?)
        .cloned()
        .ok_or(Error::NoClipAt {
            track,
            at: seconds(at)?,
        })
}

#[test]
fn split_of_a_linked_clip_splits_its_sound_at_the_same_instant_and_links_the_right_halves()
-> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        group,
        ..
    } = pair(&mut timeline)?;
    let (left, right) = timeline.split(video, seconds(3)?)?;
    assert_eq!(left, image.id);
    assert_eq!(spans(&timeline, video)?, [span(1, 3)?, span(3, 5)?]);
    assert_eq!(spans(&timeline, audio)?, [span(1, 3)?, span(3, 5)?]);
    let sound_right = clip_at(&timeline, audio, 3)?;
    assert_ne!(
        sound_right.id, sound.id,
        "la moitié droite du son est neuve"
    );
    assert_eq!(sound_right.source, span(3, 5)?);
    assert_eq!(
        members(&timeline, image.id),
        Some(vec![image.id, sound.id]),
        "les moitiés gauches gardent le groupe"
    );
    assert_eq!(timeline.link_of(image.id).map(LinkGroup::id), Some(group));
    let mut rights = vec![right, sound_right.id];
    rights.sort();
    assert_eq!(
        members(&timeline, right),
        Some(rights),
        "les droites en forment un neuf"
    );
    assert_ne!(timeline.link_of(right).map(LinkGroup::id), Some(group));
    assert_eq!(timeline.link_groups().count(), 2);
    timeline.check_invariants()
}

#[test]
fn split_refused_on_a_member_writes_nothing_on_any_track() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        sound,
        ..
    } = pair_with_sound(&mut timeline, (1, 3))?;
    let was = state(&timeline);
    assert_eq!(
        timeline.split(video, seconds(4)?),
        Err(failed(
            sound.id,
            Error::NoClipAt {
                track: audio,
                at: seconds(4)?
            }
        )),
        "le son finit en 3 s : rien à scinder en 4 s sur sa piste"
    );
    assert_eq!(
        timeline.split(video, seconds(3)?),
        Err(failed(
            sound.id,
            Error::AtBoundary {
                clip: sound.id,
                at: seconds(3)?
            }
        )),
        "3 s est la fin du son"
    );
    assert_eq!(state(&timeline), was, "rien n'est écrit, index compris");
    timeline.split(audio, seconds(2)?)?;
    assert_eq!(spans(&timeline, video)?, [span(1, 2)?, span(2, 5)?]);
    assert_eq!(spans(&timeline, audio)?, [span(1, 2)?, span(2, 3)?]);
    timeline.check_invariants()
}

#[test]
fn move_clip_of_a_linked_clip_moves_its_members_by_the_same_delta_even_across_tracks() -> TestResult
{
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        media,
        ..
    } = pair(&mut timeline)?;
    timeline.move_clip(image.id, to(video, 3)?, &media)?;
    assert_eq!(spans(&timeline, video)?, [span(3, 7)?]);
    assert_eq!(spans(&timeline, audio)?, [span(3, 7)?], "le son suit");
    let other = timeline.add_track(TrackKind::Video, "V2")?;
    timeline.move_clip(sound.id, to(audio, 0)?, &media)?;
    assert_eq!(
        spans(&timeline, video)?,
        [span(0, 4)?],
        "et l'image suit le son"
    );
    timeline.move_clip(image.id, to(other, 2)?, &media)?;
    assert_eq!(spans(&timeline, video)?, []);
    assert_eq!(spans(&timeline, other)?, [span(2, 6)?]);
    assert_eq!(
        spans(&timeline, audio)?,
        [span(2, 6)?],
        "le son suit du même écart, sur sa piste"
    );
    assert_eq!(members(&timeline, image.id), Some(vec![image.id, sound.id]));
    timeline.check_invariants()
}

#[test]
fn move_clip_refused_on_a_member_names_it_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        media,
        ..
    } = pair(&mut timeline)?;
    let blocker = clip_of(&mut timeline, media.id, span(0, 2)?, 6)?;
    timeline.add_clip(audio, blocker.clone())?;
    let was = state(&timeline);
    assert_eq!(
        timeline.move_clip(image.id, to(video, 4)?, &media),
        Err(failed(
            sound.id,
            Error::Collision {
                clip: sound.id,
                with: blocker.id
            }
        )),
        "l'image a la place, le son non"
    );
    lock(&mut timeline, audio, true)?;
    assert_eq!(
        timeline.move_clip(image.id, to(video, 0)?, &media),
        Err(failed(sound.id, Error::TrackLocked { track: audio })),
        "le verrou d'un membre retient le déplacement"
    );
    lock(&mut timeline, audio, false)?;
    assert_eq!(state(&timeline), was, "rien n'est écrit, index compris");
    timeline.check_invariants()
}

#[test]
fn move_clip_onto_the_track_of_a_member_is_refused_by_the_link_not_by_the_member() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        audio,
        image,
        sound,
        media,
        ..
    } = pair(&mut timeline)?;
    let was = state(&timeline);
    assert_eq!(
        timeline.move_clip(image.id, to(audio, 8)?, &media),
        Err(LinkError::SameTrackLink {
            track: audio,
            a: image.id,
            b: sound.id,
        }
        .into()),
        "deux membres ne partagent pas une piste"
    );
    assert_eq!(state(&timeline), was, "rien n'est écrit, index compris");
    timeline.check_invariants()
}

#[test]
fn slide_moves_the_named_clip_between_its_neighbours_and_keeps_its_link() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        media,
        ..
    } = pair(&mut timeline)?;
    let first = clip_of(&mut timeline, media.id, span(0, 1)?, 0)?;
    let last = clip_of(&mut timeline, media.id, span(5, 7)?, 5)?;
    timeline.add_clip(video, first)?;
    timeline.add_clip(video, last)?;
    let catalog: MediaCatalog = [media].into_iter().collect();
    timeline.slide(image.id, seconds(1)?, &catalog)?;
    assert_eq!(
        spans(&timeline, video)?,
        [span(0, 2)?, span(2, 6)?, span(6, 7)?]
    );
    assert_eq!(
        spans(&timeline, audio)?,
        [span(1, 5)?],
        "le son ne suit pas"
    );
    assert_eq!(
        members(&timeline, image.id),
        Some(vec![image.id, sound.id]),
        "désynchronisé, le lien reste"
    );
    timeline.check_invariants()
}

#[test]
fn insert_splits_the_crossed_member_alone_and_links_neither_half_anew() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        media,
        ..
    } = pair(&mut timeline)?;
    let inserted = clip_of(&mut timeline, media.id, span(0, 1)?, 0)?;
    let insertion = Insertion {
        track: video,
        at: seconds(3)?,
        ripple_all_tracks: false,
    };
    timeline.insert(inserted, insertion)?;
    assert_eq!(
        spans(&timeline, video)?,
        [span(1, 3)?, span(3, 4)?, span(4, 6)?]
    );
    assert_eq!(
        spans(&timeline, audio)?,
        [span(1, 5)?],
        "le son n'est pas scindé"
    );
    let right = clip_at(&timeline, video, 4)?;
    assert_eq!(
        members(&timeline, image.id),
        Some(vec![image.id, sound.id]),
        "la moitié gauche garde le lien"
    );
    assert_eq!(members(&timeline, right.id), None, "la droite est seule");
    timeline.check_invariants()
}
