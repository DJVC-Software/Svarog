use std::num::NonZeroU32;

use super::*;
use crate::clip::Clip;
use crate::duck::{Depth, Duck};
use crate::frame_rate::FrameRate;
use crate::marker::{Marker, MarkerColor};
use crate::media_ref::MediaRef;
use crate::timeline::TimelineSettings;
use crate::track::TrackKind;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `hundredths` centièmes de seconde.
fn at(hundredths: i64) -> Result<Timecode, Error> {
    Timecode::new(hundredths, 100)
}

/// Une timeline à 25 i/s, sans piste.
fn timeline() -> Result<Timeline, Error> {
    let base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_080, 1_920))?;
    Ok(Timeline::new(settings))
}

/// Un clip de son de `[from, to)`, en centièmes, posé sur `track`.
fn lay(timeline: &mut Timeline, track: TrackId, (from, to): (i64, i64)) -> Result<ClipId, Error> {
    let media = MediaRef {
        id: timeline.fresh()?,
        duration: at(6_000)?,
        has_video: false,
        audio_channels: 2,
        frame_rate: None,
    };
    let source = TimeRange::new(Timecode::ZERO, at(to - from)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, at(from)?)?;
    let id = clip.id;
    timeline.add_clip(track, clip)?;
    Ok(id)
}

/// Le dialogue type : deux voix, quatre répliques bout à bout ou presque
/// (0,48–2 ; 2–3,52 sur l'autre voix ; 3,52–5 ; 5–6,48), et une musique
/// sous tout, baissée de 9 dB sous chacune des deux voix si `ducked`.
struct Dialogue {
    timeline: Timeline,
    voices: [TrackId; 2],
    music: TrackId,
    lines: Vec<ClipId>,
}

fn dialogue() -> Result<Dialogue, Error> {
    let mut timeline = timeline()?;
    let first = timeline.add_track(TrackKind::Audio, "Voix A")?;
    let second = timeline.add_track(TrackKind::Audio, "Voix B")?;
    let music = timeline.add_track(TrackKind::Audio, "Musique")?;
    let mut lines = Vec::new();
    for (track, span) in [
        (first, (48, 200)),
        (second, (200, 352)),
        (first, (352, 500)),
        (second, (500, 648)),
    ] {
        lines.push(lay(&mut timeline, track, span)?);
    }
    lay(&mut timeline, music, (0, 800))?;
    Ok(Dialogue {
        timeline,
        voices: [first, second],
        music,
        lines,
    })
}

/// La musique de `dialogue` baissée de `depth` dB sous `under`.
fn duck(dialogue: &mut Dialogue, under: TrackId, depth: i32) -> TestResult {
    let track = dialogue.timeline.track_mut(dialogue.music);
    let track = track.ok_or("piste de musique")?;
    track.duck = Some(Duck {
        under,
        depth: Depth::new(depth)?,
    });
    Ok(())
}

/// Les alertes de `timeline` sous les seuils par défaut.
fn alerts(timeline: &Timeline) -> Result<Vec<Alert>, Error> {
    check_mix(timeline, &MixThresholds::default())
}

/// La musique de `dialogue` baissée de 9 dB sous la voix A seulement.
fn ducked_under_first(dialogue: &mut Dialogue) -> TestResult {
    let first = dialogue.voices[0];
    duck(dialogue, first, 9)
}

#[test]
fn a_line_started_0_12_s_before_the_other_ends_is_found_once() -> TestResult {
    let mut dialogue = dialogue()?;
    let late = dialogue
        .timeline
        .remove_clip(dialogue.lines[1])
        .ok_or("réplique")?;
    let early = Clip {
        position: at(188)?,
        ..late
    };
    dialogue.timeline.add_clip(dialogue.voices[1], early)?;
    let overlaps: Vec<Alert> = alerts(&dialogue.timeline)?
        .into_iter()
        .filter(|alert| alert.defect == Defect::VoiceOverlap)
        .collect();
    assert_eq!(overlaps.len(), 1);
    assert_eq!(overlaps[0].range, TimeRange::new(at(188)?, at(12)?)?);
    assert_eq!(overlaps[0].clips, [dialogue.lines[0], dialogue.lines[1]]);
    assert_eq!(overlaps[0].tracks, dialogue.voices);
    Ok(())
}

#[test]
fn a_blank_of_0_6_s_between_two_lines_is_found_once_and_0_4_s_is_not() -> TestResult {
    let mut dialogue = dialogue()?;
    for (line, start) in [(2, 412), (3, 600)] {
        let clip = dialogue
            .timeline
            .remove_clip(dialogue.lines[line])
            .ok_or("réplique")?;
        let track = dialogue.voices[line % 2];
        let moved = Clip {
            position: at(start)?,
            ..clip
        };
        dialogue.timeline.add_clip(track, moved)?;
    }
    let gaps: Vec<Alert> = alerts(&dialogue.timeline)?
        .into_iter()
        .filter(|alert| alert.defect == Defect::DialogueGap)
        .collect();
    assert_eq!(gaps.len(), 1);
    assert_eq!(gaps[0].range, TimeRange::new(at(352)?, at(60)?)?);
    assert_eq!(gaps[0].clips, [dialogue.lines[1], dialogue.lines[2]]);
    Ok(())
}

#[test]
fn a_music_that_never_ducks_is_found_once_over_the_whole_dialogue() -> TestResult {
    let dialogue = dialogue()?;
    let found = alerts(&dialogue.timeline)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].defect, Defect::MusicNotDucked { drop: 0 });
    assert_eq!(found[0].range, TimeRange::new(at(48)?, at(600)?)?);
    assert_eq!(found[0].tracks, [dialogue.music, dialogue.voices[0]]);
    Ok(())
}

/// Une piste guide (SV-485) ne part pas au rendu : sa musique qui ne
/// baisse pas sous la voix n'est pas celle du mix exporté.
#[test]
fn a_guide_music_is_not_counted_as_the_exported_mix() -> TestResult {
    let mut dialogue = dialogue()?;
    let music = dialogue.timeline.track_mut(dialogue.music);
    music.ok_or("piste de musique")?.guide = true;
    assert!(alerts(&dialogue.timeline)?.is_empty());
    Ok(())
}

#[test]
fn a_music_ducked_under_one_voice_only_is_found_under_the_other() -> TestResult {
    let mut dialogue = dialogue()?;
    ducked_under_first(&mut dialogue)?;
    let found = alerts(&dialogue.timeline)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].range, TimeRange::new(at(200)?, at(448)?)?);
    assert_eq!(found[0].tracks, [dialogue.music, dialogue.voices[1]]);
    Ok(())
}

#[test]
fn a_music_ducked_by_6_db_drops_too_little() -> TestResult {
    let mut dialogue = dialogue()?;
    let first = dialogue.voices[0];
    duck(&mut dialogue, first, 6)?;
    let silent = dialogue.timeline.track_mut(dialogue.voices[1]);
    silent.ok_or("voix B")?.muted = true;
    let found: Vec<Alert> = alerts(&dialogue.timeline)?
        .into_iter()
        .filter(|alert| matches!(alert.defect, Defect::MusicNotDucked { .. }))
        .collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].defect, Defect::MusicNotDucked { drop: 6 });
    assert_eq!(found[0].range, TimeRange::new(at(48)?, at(452)?)?);
    Ok(())
}

#[test]
fn a_clean_dialogue_raises_nothing() -> TestResult {
    let mut dialogue = dialogue()?;
    let narration = dialogue.timeline.add_track(TrackKind::Audio, "Voix")?;
    for voice in dialogue.voices {
        let track = dialogue.timeline.track_mut(voice).ok_or("voix")?;
        track.muted = true;
    }
    lay(&mut dialogue.timeline, narration, (48, 200))?;
    lay(&mut dialogue.timeline, narration, (220, 400))?;
    duck(&mut dialogue, narration, 12)?;
    assert_eq!(alerts(&dialogue.timeline)?, []);
    Ok(())
}

#[test]
fn an_effect_80_ms_after_its_marker_is_found_and_one_at_40_ms_is_not() -> TestResult {
    let mut timeline = timeline()?;
    let effects = timeline.add_track(TrackKind::Audio, "Bruitages")?;
    let late = lay(&mut timeline, effects, (108, 140))?;
    lay(&mut timeline, effects, (304, 340))?;
    lay(&mut timeline, effects, (600, 640))?;
    for (rank, mark) in [100, 300].into_iter().enumerate() {
        let marker = Marker {
            id: timeline.fresh()?,
            at: at(mark)?,
            label: format!("impact {rank}"),
            color: MarkerColor::Red,
            note: None,
        };
        timeline.markers_mut().insert(marker)?;
    }
    let found = alerts(&timeline)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].defect, Defect::EffectOffMarker { offset: at(8)? });
    assert_eq!(found[0].range, TimeRange::new(at(100)?, at(8)?)?);
    assert_eq!(found[0].clips, [late]);
    Ok(())
}

#[test]
fn the_ducking_names_the_roles_before_the_names_do() -> TestResult {
    let mut timeline = timeline()?;
    let speaker = timeline.add_track(TrackKind::Audio, "A1")?;
    let bed = timeline.add_track(TrackKind::Audio, "Voix off")?;
    let other = timeline.add_track(TrackKind::Audio, "A3")?;
    let track = timeline.track_mut(bed).ok_or("piste")?;
    track.duck = Some(Duck {
        under: speaker,
        depth: Depth::new(9)?,
    });
    let role = |id| {
        timeline
            .track(id)
            .and_then(|track| Role::of(&timeline, track))
    };
    assert_eq!(role(speaker), Some(Role::Voice));
    assert_eq!(role(bed), Some(Role::Music));
    assert_eq!(role(other), None);
    Ok(())
}

#[test]
fn a_loudness_off_target_spans_the_mix_and_one_within_tolerance_does_not() -> TestResult {
    let thresholds = MixThresholds::default();
    let quiet = MixLevels {
        integrated: -183,
        frame_peaks: vec![Some(-60); 10],
    };
    let found = level_alerts(&quiet, at(100)?, &thresholds)?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].defect, Defect::Loudness { measured: -183 });
    assert_eq!(found[0].range, TimeRange::new(Timecode::ZERO, at(100)?)?);
    let close = MixLevels {
        integrated: -149,
        ..quiet
    };
    assert_eq!(level_alerts(&close, at(100)?, &thresholds)?, []);
    Ok(())
}

#[test]
fn consecutive_frames_over_the_ceiling_make_one_alert_with_their_highest_peak() -> TestResult {
    let levels = MixLevels {
        integrated: -140,
        frame_peaks: vec![Some(-30), Some(-5), Some(-2), None, Some(-8), Some(-9)],
    };
    let found = level_alerts(&levels, at(55)?, &MixThresholds::default())?;
    let expected = [
        (Defect::TruePeak { measured: -2 }, (10, 20)),
        (Defect::TruePeak { measured: -8 }, (40, 15)),
    ];
    assert_eq!(found.len(), expected.len());
    for (alert, (defect, (start, length))) in found.iter().zip(expected) {
        assert_eq!(alert.defect, defect);
        assert_eq!(alert.range, TimeRange::new(at(start)?, at(length)?)?);
    }
    assert_eq!(levels.true_peak(), Some(-2));
    Ok(())
}

/// Une voix et une musique baissée de `depth` dB sous elle : combien
/// d'alertes `music_not_ducked` le contrôle par défaut lève.
fn not_ducked_at(depth: Depth) -> Result<usize, Box<dyn std::error::Error>> {
    let mut timeline = timeline()?;
    let voice = timeline.add_track(TrackKind::Audio, "Voix")?;
    let music = timeline.add_track(TrackKind::Audio, "Musique")?;
    lay(&mut timeline, voice, (48, 200))?;
    lay(&mut timeline, music, (0, 800))?;
    timeline.track_mut(music).ok_or("musique")?.duck = Some(Duck {
        under: voice,
        depth,
    });
    Ok(alerts(&timeline)?
        .iter()
        .filter(|alert| matches!(alert.defect, Defect::MusicNotDucked { .. }))
        .count())
}

/// Un ducking posé par défaut tient le contrôle par défaut, et un décibel
/// de moins ne le tient plus (SV-474) : les deux valeurs ne peuvent pas se
/// désaccorder sans faire tomber ce test.
#[test]
fn a_default_duck_passes_the_default_check_and_one_db_less_does_not() -> TestResult {
    assert_eq!(not_ducked_at(Duck::DEFAULT_DEPTH)?, 0);
    let less = Depth::new(Duck::DEFAULT_DEPTH.value() - 1)?;
    assert_eq!(not_ducked_at(less)?, 1);
    Ok(())
}
