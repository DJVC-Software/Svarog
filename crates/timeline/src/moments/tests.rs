//! Les gestes d'un montage, à leur instant.

use super::{Gestures, Moment, MomentKind, is_music_track};
use crate::error::Error;
use crate::fixtures;
use crate::timecode::Timecode;

fn at(num: i64, den: u32) -> Result<Timecode, Error> {
    Timecode::new(num, den)
}

fn kinds(moments: &[Moment]) -> Vec<(Timecode, MomentKind)> {
    moments
        .iter()
        .map(|moment| (moment.at, moment.kind))
        .collect()
}

#[test]
fn a_shot_a_title_or_a_music_at_the_start_is_not_a_gesture() -> Result<(), Error> {
    let gestures = Gestures {
        shots: vec![at(0, 1)?, at(1, 25)?, at(4, 1)?],
        texts: vec![at(0, 1)?, at(2, 1)?],
        music: vec![at(0, 1)?, at(10, 1)?],
        speech: Vec::new(),
    };
    let found = kinds(&gestures.moments());
    assert_eq!(
        found,
        vec![
            (at(2, 1)?, MomentKind::Text),
            (at(4, 1)?, MomentKind::Cut),
            (at(10, 1)?, MomentKind::Music),
        ]
    );
    Ok(())
}

#[test]
fn two_tracks_cut_together_make_one_cut() -> Result<(), Error> {
    let gestures = Gestures {
        shots: vec![at(3, 1)?, at(3, 1)?],
        ..Gestures::default()
    };
    assert_eq!(gestures.moments().len(), 1);
    Ok(())
}

#[test]
fn a_silence_is_a_pause_of_seven_tenths_between_two_lines() -> Result<(), Error> {
    let gestures = Gestures {
        // 0–2 s, puis 2,5–4 s (une respiration), puis 5–6 s (une pause).
        speech: vec![
            (at(5, 1)?, at(1, 1)?),
            (at(0, 1)?, at(2, 1)?),
            (at(5, 2)?, at(3, 2)?),
        ],
        ..Gestures::default()
    };
    let found = kinds(&gestures.moments());
    assert_eq!(found, vec![(at(4, 1)?, MomentKind::Silence)]);
    Ok(())
}

#[test]
fn overlapping_lines_leave_no_silence_between_them() -> Result<(), Error> {
    let gestures = Gestures {
        speech: vec![
            (at(0, 1)?, at(10, 1)?),
            (at(2, 1)?, at(1, 1)?),
            (at(8, 1)?, at(1, 1)?),
        ],
        ..Gestures::default()
    };
    assert!(gestures.moments().is_empty());
    Ok(())
}

#[test]
fn a_timeline_is_read_by_the_same_rules() -> Result<(), Box<dyn std::error::Error>> {
    let mut timeline = fixtures::multitrack()?;
    let found = kinds(&Gestures::of(&timeline)?.moments());
    assert_eq!(
        found,
        vec![(at(2, 1)?, MomentKind::Cut), (at(2, 1)?, MomentKind::Text)],
        "la coupe et le tiers inférieur en 2 s ; « A1 » n'est ni voix ni musique"
    );
    let audio = timeline.tracks()[1].id();
    timeline.track_mut(audio).ok_or("piste")?.name = "Musique".to_owned();
    let music = Gestures::of(&timeline)?;
    assert_eq!(
        music.music,
        vec![at(0, 1)?],
        "la musique entre avec la vidéo"
    );
    Ok(())
}

#[test]
fn a_music_track_is_known_by_its_name() {
    assert!(is_music_track("Musique"));
    assert!(is_music_track("Music bed"));
    assert!(is_music_track("BGM 2"));
    assert!(!is_music_track("Voix"));
}
