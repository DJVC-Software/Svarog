//! Ce qu'un rognage ou un glissement de source sur un membre fait aux
//! autres : ils suivent, du même écart, chacun dans son média, d'un bloc,
//! et le refus d'un membre arrive enveloppé, le membre nommé.

use crate::catalog::MediaCatalog;
use crate::timeline::links::tests::propagation::{clip_at, pair_with_sound};
use crate::timeline::links::tests::{
    Pair, clip_of, failed, lock, media, members, pair, span, spans, state,
};
use crate::timeline::tests::{seconds, timeline};
use crate::timeline::{Trim, TrimMode};
use crate::track::TrackKind;
use crate::trim::Edge;

use super::*;

type TestResult = Result<(), Error>;

fn trim(edge: Edge, delta: i64, mode: TrimMode) -> Result<Trim, Error> {
    Ok(Trim {
        edge,
        delta: seconds(delta)?,
        mode,
    })
}

#[test]
fn trim_of_a_linked_clip_trims_its_members_by_the_same_edge_and_delta() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        media,
        ..
    } = pair(&mut timeline)?;
    timeline.trim(image.id, trim(Edge::Out, 2, TrimMode::Plain)?, &media)?;
    assert_eq!(spans(&timeline, video)?, [span(1, 7)?]);
    assert_eq!(
        spans(&timeline, audio)?,
        [span(1, 7)?],
        "le son s'étend aussi"
    );
    timeline.trim(sound.id, trim(Edge::In, 1, TrimMode::Ripple)?, &media)?;
    assert_eq!(spans(&timeline, audio)?, [span(1, 6)?]);
    assert_eq!(
        spans(&timeline, video)?,
        [span(1, 6)?],
        "et l'image suit le son"
    );
    assert_eq!(
        clip_at(&timeline, video, 1)?.source,
        span(2, 7)?,
        "la source a suivi"
    );
    assert_eq!(clip_at(&timeline, audio, 1)?.source, span(2, 7)?);
    assert_eq!(members(&timeline, image.id), Some(vec![image.id, sound.id]));
    timeline.check_invariants()
}

#[test]
fn trim_refused_on_a_member_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        audio,
        image,
        sound,
        media,
        ..
    } = pair_with_sound(&mut timeline, (3, 7))?;
    let was = state(&timeline);
    let exhausted = Error::SourceExhausted {
        clip: sound.id,
        media: sound.media,
    };
    assert_eq!(
        timeline.trim(image.id, trim(Edge::Out, 2, TrimMode::Plain)?, &media),
        Err(failed(sound.id, exhausted.clone())),
        "l'image a la source, le son finit à 7 s dans un média de 8 s"
    );
    assert_eq!(
        timeline.trim(sound.id, trim(Edge::Out, 2, TrimMode::Plain)?, &media),
        Err(exhausted),
        "nommé, le son refuse tel quel"
    );
    lock(&mut timeline, audio, true)?;
    assert_eq!(
        timeline.trim(image.id, trim(Edge::Out, -1, TrimMode::Ripple)?, &media),
        Err(failed(sound.id, Error::TrackLocked { track: audio }))
    );
    lock(&mut timeline, audio, false)?;
    assert_eq!(state(&timeline), was, "rien n'est écrit, index compris");
    timeline.check_invariants()
}

#[test]
fn trim_of_linked_clips_of_different_media_reads_each_in_the_catalog() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        media: filmed,
        ..
    } = pair(&mut timeline)?;
    let dub = media(timeline.fresh()?, 6)?;
    let other = timeline.add_track(TrackKind::Audio, "A2")?;
    let voice = clip_of(&mut timeline, dub.id, span(1, 5)?, 1)?;
    timeline.add_clip(other, voice.clone())?;
    timeline.unlink(image.id)?;
    timeline.link(&[image.id, voice.id])?;
    let was = state(&timeline);
    let refused = timeline.trim(image.id, trim(Edge::Out, 1, TrimMode::Plain)?, &filmed);
    assert_eq!(
        refused,
        Err(failed(
            voice.id,
            Error::WrongMedia {
                clip: voice.id,
                media: filmed.id,
                expected: dub.id,
            }
        )),
        "un média seul ne dit rien de ce que la voix peut jouer"
    );
    assert_eq!(state(&timeline), was, "rien n'est écrit");
    let catalog: MediaCatalog = [filmed, dub].into_iter().collect();
    timeline.trim(image.id, trim(Edge::Out, 1, TrimMode::Plain)?, &catalog)?;
    assert_eq!(spans(&timeline, video)?, [span(1, 6)?]);
    assert_eq!(spans(&timeline, other)?, [span(1, 6)?]);
    assert_eq!(
        spans(&timeline, audio)?,
        [span(1, 5)?],
        "le son délié reste"
    );
    timeline.check_invariants()
}

#[test]
fn slip_of_a_linked_clip_slips_its_members_by_the_same_delta_and_refuses_as_one() -> TestResult {
    let mut timeline = timeline()?;
    let Pair {
        video,
        audio,
        image,
        sound,
        media,
        ..
    } = pair_with_sound(&mut timeline, (3, 7))?;
    timeline.slip(image.id, seconds(1)?, &media)?;
    assert_eq!(clip_at(&timeline, video, 1)?.source, span(2, 6)?);
    assert_eq!(
        clip_at(&timeline, audio, 1)?.source,
        span(4, 8)?,
        "le son glisse d'autant"
    );
    assert_eq!(spans(&timeline, audio)?, [span(1, 5)?], "sans bouger");
    let was = state(&timeline);
    assert_eq!(
        timeline.slip(image.id, seconds(1)?, &media),
        Err(failed(
            sound.id,
            Error::SourceExhausted {
                clip: sound.id,
                media: sound.media
            }
        )),
        "l'image a la source, le son est au bout du média"
    );
    assert_eq!(state(&timeline), was, "rien n'est écrit, index compris");
    timeline.check_invariants()
}
