//! Le partage du montage à quatre pistes du domaine : une vidéo coupée,
//! une voix sur une piste audio, des titres.

use std::error::Error as StdError;

use svarog_timeline::{Duck, Level, Ratio, Timeline, Volume, fixtures};

use super::super::print::tests::{index, retouched};
use super::{Reason, split};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les identifiants des clips de `timeline`, piste par piste.
fn clips(timeline: &Timeline) -> Vec<Vec<svarog_timeline::ClipId>> {
    let tracks = timeline.tracks().iter();
    tracks
        .map(|track| track.clips().values().map(|clip| clip.id).collect())
        .collect()
}

/// Tue : un clip simple rendu par le serveur, ou une source oubliée.
#[test]
fn a_plain_montage_mixes_everything_live_and_renders_no_stem() -> TestResult {
    let timeline = fixtures::multitrack()?;
    let media = index(&timeline, &[])?;
    let live = split((&timeline, &serde_json::to_value(&timeline)?), &media)?;
    assert!(live.fallback.is_empty());
    assert!(live.stem.is_none());
    let mut used: Vec<_> = timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values().map(|clip| clip.media))
        .collect();
    used.sort();
    used.dedup();
    assert_eq!(live.sources, used);
    Ok(())
}

/// Tue : un clip à effets mixé en direct, ou la tige qui garderait les
/// autres — un volume touché ailleurs la rendrait de nouveau.
#[test]
fn a_clip_with_effects_alone_goes_to_the_stem() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let media = index(&timeline, &[])?;
    retouched(&mut timeline, (1, 0), |clip| {
        clip.effects.low = Level::new(6)?;
        Ok(())
    })?;
    let voice = clips(&timeline)[1][0];
    let live = split((&timeline, &serde_json::to_value(&timeline)?), &media)?;
    assert_eq!(live.fallback, [(voice, Reason::Effects)]);
    let stem = live.stem.ok_or("pas de tige")?;
    assert_eq!(clips(&stem).concat(), [voice]);
    retouched(&mut timeline, (0, 0), |clip| {
        clip.volume = Volume::new(20)?;
        Ok(())
    })?;
    let again = split((&timeline, &serde_json::to_value(&timeline)?), &media)?
        .stem
        .ok_or("pas de tige")?;
    assert_eq!(serde_json::to_value(&again)?, serde_json::to_value(&stem)?);
    Ok(())
}

/// Tue : une vitesse autre que ×1 lue en direct à ×1.
#[test]
fn a_clip_at_another_speed_goes_to_the_stem() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let media = index(&timeline, &[])?;
    retouched(&mut timeline, (1, 0), |clip| {
        clip.speed = Ratio::new(1, 2)?;
        Ok(())
    })?;
    let live = split((&timeline, &serde_json::to_value(&timeline)?), &media)?;
    assert_eq!(live.fallback, [(clips(&timeline)[1][0], Reason::Speed)]);
    Ok(())
}

/// Tue : une musique qui baisse mixée sans son ducking, ou la voix ôtée
/// de la tige, qui n'y ferait plus rien baisser — ou gardée audible, qui
/// s'y entendrait deux fois.
#[test]
fn a_ducked_track_renders_under_its_voice_kept_silent() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let media = index(&timeline, &[])?;
    let (video, audio) = (timeline.tracks()[0].id(), timeline.tracks()[1].id());
    let depth = Level::new(9)?;
    timeline.track_mut(audio).ok_or("piste A1")?.duck = Some(Duck {
        under: video,
        depth,
    });
    let ids = clips(&timeline);
    let live = split((&timeline, &serde_json::to_value(&timeline)?), &media)?;
    assert_eq!(live.fallback, [(ids[1][0], Reason::Ducking)]);
    let stem = live.stem.ok_or("pas de tige")?;
    assert_eq!(clips(&stem)[..2], ids[..2]);
    let voices = stem.tracks()[0].clips().values();
    assert!(
        voices
            .map(|clip| clip.volume.percent())
            .all(|percent| percent == 0)
    );
    Ok(())
}

/// Tue : un clip muet compté comme une source, une piste tue rendue.
#[test]
fn a_silent_media_and_a_muted_track_are_neither_live_nor_rendered() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let ids = clips(&timeline);
    let silent: Vec<_> = timeline.tracks()[0]
        .clips()
        .values()
        .map(|clip| clip.media)
        .collect();
    let media = index(&timeline, &silent)?;
    let audio = timeline.tracks()[1].id();
    timeline.track_mut(audio).ok_or("piste A1")?.muted = true;
    retouched(&mut timeline, (1, 0), |clip| {
        clip.reverse = true;
        Ok(())
    })?;
    let live = split((&timeline, &serde_json::to_value(&timeline)?), &media)?;
    assert!(
        live.sources.is_empty() && live.fallback.is_empty(),
        "{ids:?}"
    );
    Ok(())
}
