//! Les deux empreintes, sur la timeline écrite par le domaine lui-même :
//! un champ mal nommé dans les tables se verrait ici, et non dans la
//! fenêtre.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_media::MediaIndex;
use svarog_timeline::{
    Clip, Duck, Level, MediaId, Pan, TimeRange, Timecode, Timeline, Volume, fixtures,
};

use super::{Montage, Side, fingerprint};

type TestResult = Result<(), Box<dyn StdError>>;
type Built<T> = Result<T, Box<dyn StdError>>;

/// `n` secondes.
pub(in crate::tools::preview::play) fn seconds(n: i64) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(n, 1)?)
}

/// L'index des médias de `timeline`, des vidéos de 10 s sonores sauf `silent`.
pub(in crate::tools::preview::play) fn index(
    timeline: &Timeline,
    silent: &[MediaId],
) -> Built<MediaIndex> {
    let digest = "0".repeat(64);
    let mut entries = Vec::new();
    for track in timeline.tracks() {
        for clip in track.clips_in(TimeRange::new(seconds(0)?, seconds(100)?)?) {
            let sound = if silent.contains(&clip.media) {
                String::new()
            } else {
                r#",{"Audio":{"codec":"aac","sample_rate":48000,"channels":2,"layout":null,"language":null}}"#.to_owned()
            };
            entries.push(format!(
                concat!(
                    r#""{id}":{{"path":"{id}.mp4","fingerprint":{{"size":1,"head":"{digest}","#,
                    r#""tail":"{digest}","duration":"10/1"}},"info":{{"container":"mov,mp4","#,
                    r#""duration":"10/1","streams":[{{"Video":{{"codec":"h264","width":320,"#,
                    r#""height":240,"frame_rate":"25/1","pixel_format":"yuv420p","color":null}}}}"#,
                    r#"{sound}]}},"proxy":null,"imported_at":0}}"#
                ),
                id = serde_json::to_string(&clip.media)?,
                digest = digest,
                sound = sound,
            ));
        }
    }
    let json = format!(r#"{{"entries":{{{}}}}}"#, entries.join(","));
    Ok(serde_json::from_str(&json)?)
}

/// Les empreintes de l'image et du son de `timeline` sur `media`.
fn prints(timeline: &Timeline, media: &MediaIndex) -> Result<(String, String), Box<dyn StdError>> {
    let written = serde_json::to_value(timeline)?;
    Ok(written_prints(&written, timeline.duration(), media)?)
}

/// Les mêmes, de la timeline déjà écrite.
fn written_prints(
    written: &Value,
    duration: Timecode,
    media: &MediaIndex,
) -> Result<(String, String), serde_json::Error> {
    let montage = Montage {
        written,
        duration,
        media,
    };
    Ok((
        fingerprint(&montage, Side::Picture)?,
        fingerprint(&montage, Side::Sound)?,
    ))
}

/// Le clip de la piste `track` qui joue en `at` secondes, retouché par
/// `tune`.
pub(in crate::tools::preview::play) fn retouched(
    timeline: &mut Timeline,
    (track, at): (usize, i64),
    tune: impl FnOnce(&mut Clip) -> TestResult,
) -> TestResult {
    let host = timeline.tracks().get(track).ok_or("piste absente")?;
    let (host, id) = (
        host.id(),
        host.clip_at(seconds(at)?).ok_or("clip absent")?.id,
    );
    let mut clip = timeline.remove_clip(id).ok_or("clip non retiré")?;
    tune(&mut clip)?;
    timeline.add_clip(host, clip)?;
    Ok(())
}

/// Le montage à quatre pistes, ses médias tous sonores.
fn montage() -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let timeline = fixtures::multitrack()?;
    let media = index(&timeline, &[])?;
    Ok((timeline, media))
}

#[test]
fn a_sound_field_changes_the_sound_print_and_leaves_the_picture_one() -> TestResult {
    let (mut timeline, media) = montage()?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 0), |clip| {
        clip.volume = Volume::new(50)?;
        clip.fade_in = seconds(1)?;
        Ok(())
    })?;
    let after_clip = prints(&timeline, &media)?;
    assert_eq!(after_clip.0, before.0, "l'image ne lit ni volume ni fondu");
    assert_ne!(after_clip.1, before.1, "le son les lit");
    let music = timeline.tracks()[1].id();
    timeline.track_mut(music).ok_or("piste A1")?.volume = Volume::new(30)?;
    let after_track = prints(&timeline, &media)?;
    assert_eq!(
        after_track.0, before.0,
        "l'image ne lit pas le volume d'une piste"
    );
    assert_ne!(after_track.1, after_clip.1);
    retouched(&mut timeline, (1, 0), |clip| {
        clip.source = TimeRange::new(seconds(3)?, seconds(5)?)?;
        Ok(())
    })?;
    let after_music = prints(&timeline, &media)?;
    assert_eq!(
        after_music.0, before.0,
        "l'image ne lit pas une piste audio"
    );
    assert_ne!(after_music.1, after_track.1, "une autre musique s'entend");
    Ok(())
}

#[test]
fn the_mix_and_the_sound_effects_change_only_the_sound_print() -> TestResult {
    let (mut timeline, media) = montage()?;
    let before = prints(&timeline, &media)?;
    let (video, under) = (timeline.tracks()[0].id(), timeline.tracks()[1].id());
    let track = timeline.track_mut(video).ok_or("piste V1")?;
    (track.solo, track.pan) = (true, Pan::new(-40)?);
    let depth = Level::new(9)?;
    track.duck = Some(Duck { under, depth });
    let after_track = prints(&timeline, &media)?;
    assert_eq!(after_track.0, before.0, "ni solo, ni pan, ni ducking");
    assert_ne!(after_track.1, before.1);
    retouched(&mut timeline, (0, 0), |clip| {
        (clip.pan, clip.effects.low) = (Pan::new(70)?, Level::new(6)?);
        Ok(())
    })?;
    let after_clip = prints(&timeline, &media)?;
    assert_eq!(after_clip.0, before.0, "ni panoramique ni effets de clip");
    assert_ne!(after_clip.1, after_track.1);
    Ok(())
}

#[test]
fn a_picture_field_changes_the_picture_print_and_leaves_the_sound_one() -> TestResult {
    let (mut timeline, media) = montage()?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 2), |clip| {
        clip.transform.opacity = svarog_timeline::Animated::Fixed(Level::new(40)?);
        clip.color.saturation = Level::new(0)?;
        Ok(())
    })?;
    let after_clip = prints(&timeline, &media)?;
    assert_ne!(after_clip.0, before.0);
    assert_eq!(
        after_clip.1, before.1,
        "le son ne lit ni transformation ni couleur"
    );
    let titles = timeline.tracks()[2].id();
    let layer = timeline
        .tracks()
        .get(2)
        .and_then(|track| track.layers().next())
        .ok_or("calque absent")?
        .id;
    let track = timeline.track_mut(titles).ok_or("piste texte")?;
    track.remove_layer(layer).ok_or("calque non retiré")?;
    let after_title = prints(&timeline, &media)?;
    assert_ne!(after_title.0, after_clip.0);
    assert_eq!(after_title.1, before.1, "le son ne lit pas une piste texte");
    Ok(())
}

#[test]
fn speed_mute_and_duration_change_both_prints() -> TestResult {
    let (mut timeline, media) = montage()?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 0), |clip| {
        clip.speed = svarog_timeline::Ratio::new(2, 1)?;
        Ok(())
    })?;
    let faster = prints(&timeline, &media)?;
    assert!(
        faster.0 != before.0 && faster.1 != before.1,
        "la vitesse joue sur les deux"
    );
    let video = timeline.tracks()[0].id();
    timeline.track_mut(video).ok_or("piste V1")?.muted = true;
    let muted = prints(&timeline, &media)?;
    assert!(
        muted.0 != faster.0 && muted.1 != faster.1,
        "muette, la piste ne sort rien"
    );
    let written = serde_json::to_value(&timeline)?;
    let longer = written_prints(&written, seconds(9)?, &media)?;
    assert!(
        longer.0 != muted.0 && longer.1 != muted.1,
        "la durée vaut pour les deux"
    );
    Ok(())
}

#[test]
fn what_the_render_does_not_read_changes_no_print() -> TestResult {
    let (mut timeline, media) = montage()?;
    let before = prints(&timeline, &media)?;
    let music = timeline.tracks()[1].id();
    let track = timeline.track_mut(music).ok_or("piste A1")?;
    track.name = "Musique".to_owned();
    track.locked = true;
    assert_eq!(prints(&timeline, &media)?, before);
    Ok(())
}

#[test]
fn a_field_the_rule_does_not_know_changes_both_prints() -> TestResult {
    let (timeline, media) = montage()?;
    let mut written = serde_json::to_value(&timeline)?;
    let before = written_prints(&written, timeline.duration(), &media)?;
    written["tracks"][0]["clips"][0]["glow"] = json!(3);
    let after = written_prints(&written, timeline.duration(), &media)?;
    assert!(after.0 != before.0 && after.1 != before.1);
    Ok(())
}

/// Le premier clip de `timeline` rendu muet, le second retiré pour qu'il
/// se déplace ; la piste audio tient la durée à 5 s.
fn moved_silent_clip(timeline: &mut Timeline) -> Result<MediaIndex, Box<dyn StdError>> {
    let second = timeline.tracks()[0]
        .clip_at(seconds(2)?)
        .ok_or("second clip")?
        .id;
    timeline.remove_clip(second).ok_or("non retiré")?;
    let first = timeline.tracks()[0]
        .clip_at(seconds(0)?)
        .ok_or("premier clip")?;
    index(timeline, &[first.media])
}

#[test]
fn moving_a_silent_clip_leaves_the_sound_print() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let media = moved_silent_clip(&mut timeline)?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 0), |clip| {
        clip.position = seconds(1)?;
        Ok(())
    })?;
    let after = prints(&timeline, &media)?;
    assert_ne!(after.0, before.0);
    assert_eq!(after.1, before.1, "un clip muet ne s'entend nulle part");
    Ok(())
}

#[test]
fn moving_a_sounding_clip_changes_both_prints() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    moved_silent_clip(&mut timeline)?;
    let media = index(&timeline, &[])?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 0), |clip| {
        clip.position = seconds(1)?;
        Ok(())
    })?;
    let after = prints(&timeline, &media)?;
    assert!(after.0 != before.0 && after.1 != before.1);
    Ok(())
}

#[test]
fn a_silent_clip_counts_for_the_sound_on_a_track_with_a_transition() -> TestResult {
    let mut timeline = fixtures::with_transition()?;
    let silent: Vec<MediaId> = timeline.tracks()[0]
        .clips_in(TimeRange::new(seconds(0)?, seconds(5)?)?)
        .map(|clip| clip.media)
        .collect();
    let media = index(&timeline, &silent)?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 2), |clip| {
        clip.source = TimeRange::new(Timecode::new(3, 2)?, seconds(3)?)?;
        Ok(())
    })?;
    let after = prints(&timeline, &media)?;
    assert_ne!(
        after.1, before.1,
        "le fondu croisé le mêle au son du voisin"
    );
    Ok(())
}
