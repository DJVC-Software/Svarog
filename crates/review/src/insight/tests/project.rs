//! La vidéo d'un projet, lue dans le texte d'un `.svarog`.

use serde_json::{Value, json};

use crate::insight::project::{Frame, video};

/// Un clip de `start` à `start + length` secondes.
fn clip(media: u64, start: &str, length: &str) -> Value {
    json!({ "enabled": true, "media": media, "position": start,
        "source": { "start": "0/1", "duration": length }, "speed": "1/1" })
}

/// Un calque texte `content` de `start` pendant `length`.
fn layer(content: &str, start: &str, length: &str) -> Value {
    json!({ "content": content, "range": { "start": start, "duration": length } })
}

/// Un projet vertical de 30 s : trois plans, un titre puis un sous-titre
/// au début, une musique et une voix de 15 s.
fn reference() -> Value {
    json!({ "schema_version": 2,
      "media": { "entries": { "7": { "path": "sons/Fond calme.mp3", "bpm": 120.0 } } },
      "subtitles": {},
      "timeline": { "settings": { "resolution": [1080, 1920] }, "tracks": [
        { "kind": "Video", "name": "V1", "clips": [clip(1, "0/1", "10/1"), clip(2, "10/1", "10/1"), clip(3, "20/1", "10/1")], "layers": [] },
        { "kind": "Text", "name": "Titres", "clips": [], "layers": [layer("Arrête de faire ça", "0/1", "2/1"), layer("Plus tard", "10/1", "2/1")] },
        { "kind": "Subtitle", "name": "Sous-titres", "clips": [], "layers": [layer("voici pourquoi", "2/1", "1/1")] },
        { "kind": "Audio", "name": "Musique", "clips": [clip(7, "0/1", "30/1")], "layers": [] },
        { "kind": "Audio", "name": "Voix", "clips": [clip(8, "0/1", "15/1")], "layers": [] }
      ] } })
}

#[test]
fn the_reference_project_tells_what_its_video_holds() -> Result<(), Box<dyn std::error::Error>> {
    let read = video(reference().to_string().as_bytes()).ok_or("pas un projet")?;
    assert!((read.seconds - 30.0).abs() < 1e-9);
    assert_eq!(read.shots, 3);
    assert!(
        (read.cuts_per_minute - 4.0).abs() < 1e-9,
        "deux coupes en une demi-minute"
    );
    assert_eq!(read.opening, "Arrête de faire ça · voici pourquoi");
    assert!(read.subtitles);
    assert_eq!(read.music.as_deref(), Some("Fond calme"));
    assert_eq!(read.tempo, Some(120.0));
    assert_eq!(read.voice, Some(0.5));
    assert_eq!(read.frame, Frame::Vertical);
    Ok(())
}

#[test]
fn a_disabled_clip_is_neither_a_shot_nor_part_of_the_length()
-> Result<(), Box<dyn std::error::Error>> {
    let mut project = reference();
    project["timeline"]["tracks"][0]["clips"][2]["enabled"] = json!(false);
    project["timeline"]["tracks"][3]["clips"] = json!([]);
    let read = video(project.to_string().as_bytes()).ok_or("pas un projet")?;
    assert_eq!(read.shots, 2);
    assert!((read.seconds - 20.0).abs() < 1e-9);
    assert_eq!(read.music, None);
    Ok(())
}

#[test]
fn a_missing_field_leaves_its_measure_empty_and_keeps_the_others()
-> Result<(), Box<dyn std::error::Error>> {
    let project = json!({ "timeline": { "tracks": [
        { "kind": "Video", "clips": [clip(1, "0/1", "6/1"), { "position": "oups" }] }
    ] } });
    let read = video(project.to_string().as_bytes()).ok_or("pas un projet")?;
    assert_eq!(read.shots, 2, "le clip illisible reste un plan");
    assert!((read.seconds - 6.0).abs() < 1e-9);
    assert_eq!(read.frame, Frame::Unknown);
    assert_eq!(read.voice, None);
    assert!(!read.subtitles);
    Ok(())
}

#[test]
fn a_text_that_is_not_a_project_gives_nothing() {
    assert!(video(b"pas du json").is_none());
    assert!(video(br#"{"timeline":{}}"#).is_none());
}

#[test]
fn a_faster_clip_lasts_less() -> Result<(), Box<dyn std::error::Error>> {
    let mut fast = clip(1, "0/1", "10/1");
    fast["speed"] = json!("2/1");
    let project = json!({ "timeline": { "tracks": [{ "kind": "Video", "clips": [fast] }] } });
    let read = video(project.to_string().as_bytes()).ok_or("pas un projet")?;
    assert!((read.seconds - 5.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn the_opening_tells_a_voice_and_a_cut_before_three_seconds()
-> Result<(), Box<dyn std::error::Error>> {
    let read = video(reference().to_string().as_bytes()).ok_or("pas un projet")?;
    assert_eq!(read.opening_voice, Some(true), "la voix part à 0 s");
    assert_eq!(
        read.opening_cut,
        Some(false),
        "les coupes tombent à 10 et 20 s"
    );
    let mut cut = reference();
    cut["timeline"]["tracks"][0]["clips"] = json!([clip(1, "0/1", "2/1"), clip(2, "2/1", "28/1")]);
    cut["timeline"]["tracks"][4]["clips"] = json!([clip(8, "5/1", "10/1")]);
    let read = video(cut.to_string().as_bytes()).ok_or("pas un projet")?;
    assert_eq!(read.opening_cut, Some(true), "un plan commence à 2 s");
    assert_eq!(read.opening_voice, Some(false), "la voix part à 5 s");
    Ok(())
}

#[test]
fn without_a_voice_track_the_opening_voice_stays_unknown() -> Result<(), Box<dyn std::error::Error>>
{
    let mut silent = reference();
    silent["timeline"]["tracks"][4]["name"] = json!("Bruitages");
    let read = video(silent.to_string().as_bytes()).ok_or("pas un projet")?;
    assert_eq!(read.opening_voice, None);
    Ok(())
}

#[test]
fn the_gestures_of_a_video_are_read_by_the_rules_of_the_montage()
-> Result<(), Box<dyn std::error::Error>> {
    use svarog_timeline::MomentKind::{Cut, Silence, Text};
    let read = video(reference().to_string().as_bytes()).ok_or("pas un projet")?;
    assert_eq!(
        read.moments,
        vec![(10.0, Cut), (10.0, Text), (20.0, Cut)],
        "la musique et le premier plan commencent avec la vidéo"
    );
    let mut project = reference();
    project["timeline"]["tracks"][2]["layers"] = json!([]);
    project["timeline"]["tracks"][4]["clips"] =
        json!([clip(8, "0/1", "5/1"), clip(9, "6/1", "9/1")]);
    let read = video(project.to_string().as_bytes()).ok_or("pas un projet")?;
    assert!(
        read.moments.contains(&(5.0, Silence)),
        "sans sous-titres, la pause entre deux clips de voix"
    );
    Ok(())
}
