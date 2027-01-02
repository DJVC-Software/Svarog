//! Les tests du déplacement : sur sa piste, sur une autre, les refus,
//! les transitions.

use crate::ids::TrackId;
use crate::timeline::reposition::tests::{
    clips_of, fade, faded, span, spans, three, track_mut, track_of,
};
use crate::timeline::tests::{placed, seconds, seconds_at, timeline};

use super::*;

type TestResult = Result<(), Error>;

fn to(track: TrackId, at: i64) -> Result<Move, Error> {
    Ok(Move {
        track,
        at: seconds(at)?,
    })
}

#[test]
fn move_clip_on_its_track_changes_its_position_and_nothing_else() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    timeline.move_clip(last.id, to(track, 9)?, &media)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(2, 5)?, span(9, 12)?]
    );
    timeline.move_clip(middle.id, to(track, 6)?, &media)?;
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(6, 9)?, span(9, 12)?],
        "dans le trou, contre le suivant"
    );
    let clips = clips_of(&timeline, track)?;
    assert_eq!(clips[0], first, "le premier ne bouge pas");
    assert_eq!(
        (clips[1].id, clips[1].source, clips[1].speed),
        (middle.id, middle.source, middle.speed),
        "ni la source ni la vitesse"
    );
    assert_eq!(timeline.duration(), seconds(12)?);
    assert_eq!(
        timeline.remove_clip(middle.id).map(|clip| clip.position),
        Some(seconds(6)?),
        "l'index a suivi"
    );
    timeline.check_invariants()
}

#[test]
fn move_clip_to_another_track_updates_the_index() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    let (other, stranger) = placed(&mut timeline, 0, 1)?;
    timeline.move_clip(middle.id, to(other, 3)?, &media)?;
    assert_eq!(clips_of(&timeline, track)?, [first, last], "parti");
    assert_eq!(
        spans(&timeline, other)?,
        [span(0, 1)?, span(3, 6)?],
        "arrivé"
    );
    let found: Vec<(TrackId, ClipId)> = timeline
        .clips_at(seconds(4)?)
        .map(|(track, clip)| (track.id(), clip.id))
        .collect();
    assert_eq!(found, [(other, middle.id)]);
    let moved = timeline.remove_clip(middle.id);
    assert_eq!(
        moved.map(|clip| (clip.position, clip.source)),
        Some((seconds(3)?, middle.source)),
        "l'index le trouve sur l'autre piste"
    );
    assert_eq!(clips_of(&timeline, other)?, [stranger]);
    timeline.check_invariants()
}

#[test]
fn move_clip_refuses_a_collision_and_writes_nothing() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [first, middle, last], media) = three(&mut timeline)?;
    let (other, stranger) = placed(&mut timeline, 4, 2)?;
    let was = (
        track_of(&timeline, track)?.clone(),
        track_of(&timeline, other)?.clone(),
    );
    let refused = timeline.move_clip(first.id, to(track, 1)?, &media);
    assert_eq!(
        refused,
        Err(Error::Collision {
            clip: first.id,
            with: middle.id,
        }),
        "[1, 3) entre dans [2, 5)"
    );
    assert_eq!(
        timeline.move_clip(last.id, to(track, 4)?, &media),
        Err(Error::Collision {
            clip: last.id,
            with: middle.id,
        }),
        "[4, 7) entre dans [2, 5), pas dans sa propre ancienne place"
    );
    assert_eq!(
        timeline.move_clip(middle.id, to(other, 3)?, &media),
        Err(Error::Collision {
            clip: middle.id,
            with: stranger.id,
        }),
        "sur l'autre piste, [3, 6) entre dans [4, 6)"
    );
    assert_eq!(
        (track_of(&timeline, track)?, track_of(&timeline, other)?),
        (&was.0, &was.1),
        "rien n'est écrit"
    );
    timeline.check_invariants()
}

#[test]
fn move_clip_refuses_a_track_whose_kind_does_not_play_the_media() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], silent) = three(&mut timeline)?;
    let audio = timeline.add_track(TrackKind::Audio, "A")?;
    let text = timeline.add_track(TrackKind::Text, "T")?;
    let was = track_of(&timeline, track)?.clone();
    let refused = timeline.move_clip(middle.id, to(audio, 0)?, &silent);
    assert_eq!(
        refused,
        Err(Error::WrongTrackKind {
            track: audio,
            kind: TrackKind::Audio,
            expected: TrackKind::Video,
        }),
        "un média muet ne va pas sur une piste audio"
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("piste TrackId(7) de nature Audio : Video attendue".to_owned())
    );
    assert_eq!(
        timeline.move_clip(middle.id, to(text, 0)?, &silent),
        Err(Error::WrongTrackKind {
            track: text,
            kind: TrackKind::Text,
            expected: TrackKind::Video,
        }),
        "une piste texte ne joue aucun média"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn move_clip_judges_the_kind_against_the_media_only_when_the_track_changes() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], silent) = three(&mut timeline)?;
    let audio = timeline.add_track(TrackKind::Audio, "A")?;
    let was = track_of(&timeline, track)?.clone();
    let voice = MediaRef {
        has_video: false,
        audio_channels: 1,
        ..silent
    };
    assert_eq!(
        timeline.move_clip(middle.id, to(track, 9)?, &voice),
        Ok(()),
        "sur sa propre piste, la nature n'est pas jugée"
    );
    let video = timeline.add_track(TrackKind::Video, "V2")?;
    assert_eq!(
        timeline.move_clip(middle.id, to(video, 0)?, &voice),
        Err(Error::WrongTrackKind {
            track: video,
            kind: TrackKind::Video,
            expected: TrackKind::Audio,
        }),
        "un média sans image ne va pas sur une piste vidéo"
    );
    timeline.move_clip(middle.id, to(audio, 0)?, &voice)?;
    assert_eq!(spans(&timeline, audio)?, [span(0, 3)?]);
    let both = MediaRef {
        has_video: true,
        ..voice
    };
    timeline.move_clip(middle.id, to(track, 2)?, &both)?;
    assert_eq!(track_of(&timeline, track)?.clips(), was.clips(), "revenu");
    timeline.check_invariants()
}

#[test]
fn move_clip_refuses_a_locked_track_on_either_side() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = three(&mut timeline)?;
    let other = timeline.add_track(TrackKind::Video, "V2")?;
    let was = track_of(&timeline, track)?.clone();
    track_mut(&mut timeline, other)?.locked = true;
    assert_eq!(
        timeline.move_clip(middle.id, to(other, 0)?, &media),
        Err(Error::TrackLocked { track: other }),
        "la piste d'arrivée"
    );
    track_mut(&mut timeline, other)?.locked = false;
    track_mut(&mut timeline, track)?.locked = true;
    assert_eq!(
        timeline.move_clip(middle.id, to(other, 0)?, &media),
        Err(Error::TrackLocked { track }),
        "la piste de départ"
    );
    assert_eq!(
        timeline.move_clip(middle.id, to(track, 9)?, &media),
        Err(Error::TrackLocked { track })
    );
    track_mut(&mut timeline, track)?.locked = false;
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    assert!(track_of(&timeline, other)?.clips().is_empty());
    timeline.check_invariants()
}

#[test]
fn move_clip_refuses_an_unknown_clip_an_unknown_track_and_another_media() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, _], media) = three(&mut timeline)?;
    let was = track_of(&timeline, track)?.clone();
    let unknown: ClipId = timeline.fresh()?;
    assert_eq!(
        timeline.move_clip(unknown, to(track, 9)?, &media),
        Err(Error::UnknownClip { clip: unknown })
    );
    let stranger: TrackId = timeline.fresh()?;
    assert_eq!(
        timeline.move_clip(middle.id, to(stranger, 9)?, &media),
        Err(Error::UnknownTrack { track: stranger })
    );
    let other = MediaRef {
        id: timeline.fresh()?,
        ..media
    };
    assert_eq!(
        timeline.move_clip(middle.id, to(track, 9)?, &other),
        Err(Error::WrongMedia {
            clip: middle.id,
            media: other.id,
            expected: media.id,
        }),
        "même vers une place libre de sa propre piste"
    );
    assert_eq!(track_of(&timeline, track)?, &was, "rien n'est écrit");
    timeline.check_invariants()
}

#[test]
fn move_clip_drops_the_transitions_of_the_clip_it_moves_and_keeps_the_others() -> TestResult {
    let mut timeline = timeline()?;
    let (track, [_, middle, last], media) = faded(&mut timeline)?;
    let fourth = seconds_at(&mut timeline, 8, 1)?;
    timeline.add_clip(track, fourth)?;
    let fade = fade(1, 2)?;
    track_mut(&mut timeline, track)?.set_transition(seconds(8)?, fade.clone())?;
    timeline.move_clip(middle.id, to(track, 9)?, &media)?;
    let placed = track_of(&timeline, track)?;
    assert_eq!(placed.transition_at(seconds(2)?), None, "sa coupe d'entrée");
    assert_eq!(
        placed.transition_at(seconds(5)?),
        None,
        "sa coupe de sortie"
    );
    assert_eq!(
        placed.transition_at(seconds(9)?),
        None,
        "la coupe neuve à l'arrivée n'en porte pas"
    );
    assert_eq!(
        placed.transition_at(seconds(8)?),
        Some(&fade),
        "la coupe entre les deux autres reste"
    );
    assert_eq!(
        spans(&timeline, track)?,
        [span(0, 2)?, span(5, 8)?, span(8, 9)?, span(9, 12)?]
    );
    timeline.move_clip(last.id, to(track, 5)?, &media)?;
    assert_eq!(
        track_of(&timeline, track)?.transition_at(seconds(8)?),
        Some(&fade),
        "vers sa propre place : rien ne change, ses fondus compris"
    );
    timeline.check_invariants()
}
