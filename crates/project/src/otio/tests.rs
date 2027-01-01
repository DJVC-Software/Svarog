//! Les tests de l'export : l'instantané de `fixtures::multitrack()`, la
//! timeline et ses marqueurs, la référence d'un média par son URL, les
//! pistes par nature ; `track` tient les enfants d'une piste — transition,
//! trous, titre, vitesse, refus.

use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use svarog_timeline::{
    Clip, FrameRate, Marker, MarkerColor, Ratio, Rgba, TextLayer, TextStyle, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackKind, fixtures,
};

use crate::domain::{Project, ProjectMeta};

use super::*;

mod nest;
mod track;

type TestResult = Result<(), Box<dyn StdError>>;

/// Une entrée d'index telle que `media` l'écrit : `clip.mp4`, 10 s,
/// vidéo 25 i/s sans son, l'empreinte du vecteur vide de BLAKE3.
const MEDIA_ENTRY: &str = concat!(
    r#"{"path":"clip.mp4","fingerprint":{"size":3,"#,
    r#""head":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""tail":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""duration":"10/1"},"info":{"container":"mov,mp4","duration":"10/1","streams":["#,
    r#"{"Video":{"codec":"h264","width":1280,"height":720,"frame_rate":"25/1","#,
    r#""pixel_format":"yuv420p","color":null}}]},"proxy":null,"imported_at":0}"#
);

/// Le répertoire d'un projet, absolu sur cet OS.
fn project_dir() -> &'static Path {
    if cfg!(windows) {
        Path::new(r"C:\projets\p")
    } else {
        Path::new("/projets/p")
    }
}

/// Le projet « Référence » sur `timeline`, sans média.
fn project(timeline: Timeline) -> Project {
    let metadata = ProjectMeta {
        name: "Référence".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    Project::new(metadata, timeline)
}

/// `project` avec `MEDIA_ENTRY` sous l'identifiant `media`, par le fichier :
/// l'index n'a pas d'autre entrée que l'import.
fn with_media(project: &Project, media: u64) -> Result<Project, Box<dyn StdError>> {
    let json = project.to_json()?;
    let indexed = json.replacen(
        r#""entries": {}"#,
        &format!(r#""entries": {{"{media}": {MEDIA_ENTRY}}}"#),
        1,
    );
    assert_ne!(indexed, json);
    Ok(Project::from_json(&indexed)?)
}

/// L'export, relu en valeur.
fn exported(project: &Project) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&to_otio(project, project_dir())?)?)
}

/// Les `OTIO_SCHEMA` des enfants de la piste `track`, dans l'ordre.
fn schemas(otio: &Value, track: usize) -> Vec<&str> {
    otio["tracks"]["children"][track]["children"]
        .as_array()
        .map(|children| {
            children
                .iter()
                .filter_map(|child| child["OTIO_SCHEMA"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// Timeline vide en 1080p à 25 i/s sur une base de 48 kHz, comme les
/// fixtures.
fn timeline() -> Result<Timeline, Box<dyn StdError>> {
    let time_base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
    Ok(Timeline::new(settings))
}

/// Clip de `seconds` secondes, source depuis zéro, posé à `at` secondes.
fn clip(timeline: &mut Timeline, at: i64, seconds: i64) -> Result<Clip, Box<dyn StdError>> {
    Ok(Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(seconds, 1)?)?,
        position: Timecode::new(at, 1)?,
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
    })
}

/// Calque `content` visible sur `[at, at + seconds)`, en blanc à 48 px.
fn layer(
    timeline: &mut Timeline,
    at: i64,
    seconds: i64,
    content: &str,
) -> Result<TextLayer, Box<dyn StdError>> {
    let style = TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: svarog_timeline::Align::Center,
        finish: svarog_timeline::Finish::default(),
    };
    let range = TimeRange::new(Timecode::new(at, 1)?, Timecode::new(seconds, 1)?)?;
    Ok(TextLayer::new(timeline.fresh()?, range, content, style)?)
}

/// Le texte est un contrat avec les lecteurs OTIO : un instantané qui
/// change se relit par `otiostat` (`tests/otio.rs`) avant d'être accepté.
#[test]
fn the_multitrack_export_is_the_snapshot() -> TestResult {
    insta::assert_snapshot!(
        "multitrack",
        to_otio(&project(fixtures::multitrack()?), project_dir())?
    );
    Ok(())
}

#[test]
fn a_known_media_is_an_external_reference_by_file_url_with_its_available_range() -> TestResult {
    let project = with_media(&project(fixtures::simple_cut()?), 2)?;
    let otio = exported(&project)?;
    let first = &otio["tracks"]["children"][0]["children"][0];
    assert_eq!(first["name"], json!("clip"));
    let reference = &first["media_reference"];
    assert_eq!(reference["OTIO_SCHEMA"], json!("ExternalReference.1"));
    let url = if cfg!(windows) {
        "file:///C:/projets/p/clip.mp4"
    } else {
        "file:///projets/p/clip.mp4"
    };
    assert_eq!(reference["target_url"], json!(url));
    assert_eq!(
        reference["available_range"]["duration"],
        json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 25, "value": 250})
    );
    let second = &otio["tracks"]["children"][0]["children"][1];
    // Un média que l'index ne connaît pas : son identifiant en décimal,
    // que le lecteur affiche, et non le `Debug` du type.
    assert_eq!(second["name"], json!("média 4"));
    assert_eq!(
        second["media_reference"]["OTIO_SCHEMA"],
        json!("MissingReference.1")
    );
    assert_eq!(second["media_reference"]["available_range"], Value::Null);
    Ok(())
}

#[test]
fn a_relative_project_dir_leaves_the_media_without_a_url_and_is_refused() -> TestResult {
    let project = with_media(&project(fixtures::simple_cut()?), 2)?;
    let error = to_otio(&project, Path::new("relatif"))
        .err()
        .ok_or("accepté")?;
    assert!(
        matches!(&error, Error::OtioRelativeMedia { path, .. } if path == &PathBuf::from("clip.mp4")),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "export OTIO : média MediaId(2), chemin clip.mp4 relatif, aucune URL file:// possible"
    );
    Ok(())
}

#[test]
fn markers_are_on_the_stack_and_a_muted_locked_track_is_disabled_and_noted() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Subtitle, "S1")?;
    let track = timeline.track_mut(video).ok_or("pas de piste")?;
    track.muted = true;
    track.locked = true;
    let id = timeline.fresh()?;
    timeline.markers_mut().insert(Marker {
        id,
        at: Timecode::new(3, 2)?,
        label: "Relire".to_owned(),
        color: MarkerColor::Purple,
        note: None,
    })?;
    let otio = exported(&project(timeline))?;
    let markers = &otio["tracks"]["markers"];
    assert_eq!(markers[0]["name"], json!("Relire"));
    assert_eq!(markers[0]["color"], json!("PURPLE"));
    assert_eq!(
        markers[0]["marked_range"]["start_time"],
        json!({"OTIO_SCHEMA": "RationalTime.1", "rate": 2, "value": 3})
    );
    let track = &otio["tracks"]["children"][0];
    assert_eq!(track["enabled"], json!(false));
    assert_eq!(track["kind"], json!("Video"));
    assert_eq!(
        track["metadata"],
        json!({"svarog": {"id": 0, "kind": "Subtitle", "locked": true}})
    );
    assert_eq!(schemas(&otio, 0), Vec::<&str>::new(), "durée nulle : rien");
    Ok(())
}

#[test]
fn the_timeline_names_the_project_and_keeps_its_schema_and_settings() -> TestResult {
    let otio = exported(&project(timeline()?))?;
    assert_eq!(otio["OTIO_SCHEMA"], json!("Timeline.1"));
    assert_eq!(otio["name"], json!("Référence"));
    assert_eq!(otio["global_start_time"], Value::Null);
    assert_eq!(
        otio["metadata"],
        json!({"svarog": {
            "schema_version": 3,
            "settings": {"time_base": 48_000, "frame_rate": "25/1", "resolution": [1920, 1080]}
        }})
    );
    assert_eq!(otio["tracks"]["OTIO_SCHEMA"], json!("Stack.1"));
    assert_eq!(otio["tracks"]["children"], json!([]));
    let text = to_otio(&project(timeline()?), project_dir())?;
    assert!(
        text.starts_with("{\n  \"OTIO_SCHEMA\": \"Timeline.1\",\n"),
        "{text}"
    );
    assert!(text.ends_with("\n}\n"), "{text}");
    Ok(())
}

#[test]
fn every_track_kind_is_video_but_audio() -> TestResult {
    let mut timeline = timeline()?;
    let kinds = [
        TrackKind::Video,
        TrackKind::Audio,
        TrackKind::Subtitle,
        TrackKind::Text,
    ];
    for kind in kinds {
        timeline.add_track(kind, "")?;
    }
    let otio = exported(&project(timeline))?;
    let written: Vec<&str> = otio["tracks"]["children"]
        .as_array()
        .ok_or("pas de pistes")?
        .iter()
        .filter_map(|track| track["kind"].as_str())
        .collect();
    assert_eq!(written, ["Video", "Audio", "Video", "Video"]);
    Ok(())
}
