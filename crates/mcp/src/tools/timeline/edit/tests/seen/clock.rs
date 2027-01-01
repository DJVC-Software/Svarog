//! `seen` à l'horloge : la forme `_display` d'un temps, tronquée au
//! millième, ne dit pas l'instant qu'elle recopie dès que la cadence ne
//! tombe pas sur des millièmes — une trame sur trois à 24 i/s, presque
//! toutes à 30 ou à 29,97.

use std::error::Error as StdError;
use std::num::NonZeroU32;

use serde_json::json;
use svarog_timeline::{
    Clip, FrameRate, Ratio, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

use super::super::{TestResult, editing, first_clip, page};
use super::{guarded, relative, seen_of};

/// Une timeline à 24 i/s et, sur sa piste, un clip posé à la première
/// trame, `1/24` s, qui joue deux secondes de son média.
fn at_24() -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base de temps nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_24, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let clip = Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?,
        position: Timecode::new(1, 24)?,
        speed: Ratio::default(),
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    timeline.add_clip(track, clip)?;
    Ok(timeline)
}

/// À 24 i/s, `seen` recopié des champs `"num/den"` passe la garde des
/// trois opérations ; recopié des `_display`, il est refusé à la
/// frontière par `invalid_time`, sous le chemin de la position, et non
/// pris pour un clip changé : `00:00:00.041` n'est pas `1/24`, et un
/// `stale_clip` le redirait à chaque nouvel essai.
#[test]
fn at_24_fps_a_seen_copied_from_the_clock_is_refused_as_a_time_not_as_stale() -> TestResult {
    let (editor, _) = editing(at_24()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let entry = page(&editor)?["clips"][0].clone();
    assert_eq!(entry["position_display"], json!("00:00:00.041"), "{entry}");
    for op in relative(&clip, &seen_of(&entry, "")) {
        assert_eq!(guarded(&editor, op)?, Ok(()));
    }
    for op in relative(&clip, &seen_of(&entry, "_display")) {
        let Err(refused) = guarded(&editor, op)? else {
            return Err("seen à l'horloge accepté".into());
        };
        assert_eq!(refused.code, "invalid_time", "{refused:?}");
        assert_eq!(
            refused.details,
            Some(json!({ "parameter": "seen.position" }))
        );
    }
    Ok(())
}
