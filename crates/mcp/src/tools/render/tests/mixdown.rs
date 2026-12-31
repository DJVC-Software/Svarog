//! `render_start {mute, variants, stems}` (SV-484) : ce que la tâche tait,
//! les fichiers qu'un seul appel met en file, et les refus.
//!
//! Le projet est écrit par l'API du domaine avec une sonde fixe : trois
//! pistes de son — l'image et son son, la voix, la musique — et une piste
//! de titres, sans ffmpeg ; les médias sont des octets sous la racine.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use svarog_media::{Error as MediaError, MediaInfo, Prober, Stream};
use svarog_project::{Project, ProjectMeta, save};
use svarog_timeline::{
    Clip, FrameRate, TimeRange, Timecode, Timeline, TimelineSettings, TrackId, TrackKind,
};

use crate::testing::{TestResult, Workspace};

use super::{
    Outcome, START, Script, bench_opening, finished, launched, refusal, scripted, success, until,
};

/// Décrit tout fichier comme un son stéréo de la durée qu'il tient.
struct Sounding(Timecode);

impl Prober for Sounding {
    fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        let sound = Stream::Audio {
            codec: "pcm_s16le".to_owned(),
            sample_rate: 48_000,
            channels: 2,
            layout: Some("stereo".to_owned()),
            language: None,
        };
        MediaInfo::new(path, "wav".to_owned(), self.0, vec![sound])
    }
}

/// Le projet écrit en `path`, et ses pistes V1, Voix, Musique, Titres.
fn project(workspace: &Workspace, path: &Path) -> Result<[TrackId; 4], Box<dyn StdError>> {
    let base = std::num::NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let tracks = [
        timeline.add_track(TrackKind::Video, "V1")?,
        timeline.add_track(TrackKind::Audio, "Voix")?,
        timeline.add_track(TrackKind::Audio, "Musique")?,
        timeline.add_track(TrackKind::Text, "Titres")?,
    ];
    let mut media = svarog_media::MediaIndex::default();
    for (track, file) in tracks
        .iter()
        .take(3)
        .zip(["plan.wav", "voix.wav", "musique.wav"])
    {
        let file = workspace.path().join(file);
        fs::write(&file, b"RIFF")?;
        let id = media.import(&Sounding(Timecode::new(10, 1)?), timeline.ids_mut(), &file)?;
        let known = media.media_ref(id).ok_or("média absent")?;
        let source = TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?;
        let clip = Clip::new(timeline.fresh()?, &known, source, Timecode::ZERO)?;
        timeline.add_clip(*track, clip)?;
    }
    let metadata = ProjectMeta {
        name: "Épisode".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    let mut written = Project::new(metadata, timeline);
    written.media = media;
    save(&written, path)?;
    Ok(tracks)
}

/// Ouvre le projet, appelle `render_start` sur `ep12.mp4` avec `extra`,
/// et rend la session, le script, la réponse, la sortie et les pistes.
async fn called(
    workspace: &Workspace,
    extra: Value,
) -> Result<(super::Session, Arc<Script>, Value, PathBuf, [TrackId; 4]), Box<dyn StdError>> {
    let path = workspace.path().join("episode.svarog");
    let tracks = project(workspace, &path)?;
    let script = Arc::new(Script::default());
    let renderer = scripted(&script, Vec::new(), Outcome::Done(finished()?));
    let mut session = bench_opening(workspace, renderer, &path).await?;
    script.release(8);
    let output = workspace.path().join("ep12.mp4");
    let mut asked = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    if let (Some(asked), Some(extra)) = (asked.as_object_mut(), extra.as_object()) {
        asked.extend(extra.clone());
    }
    let answer = session.call(START, asked).await?;
    Ok((session, script, answer, output, tracks))
}

#[tokio::test]
async fn mute_takes_names_and_ids_and_leaves_the_project_alone() -> TestResult {
    let workspace = Workspace::new()?;
    let (mut session, script, answer, _, tracks) =
        called(&workspace, json!({ "mute": ["Musique", "1", "Musique"] })).await?;
    success(&answer)?;
    let received = launched(&script, 0).await?;
    assert_eq!(received.mixdown.silenced, vec![tracks[2], tracks[1]]);
    assert!(received.mixdown.stems.is_empty());
    let inspected = session.call("timeline_inspect", json!({})).await?;
    let inspected = success(&inspected)?.to_string();
    assert!(!inspected.contains("\"muted\":true"), "{inspected}");
    session.end().await?;
    Ok(())
}

#[tokio::test]
async fn an_unknown_or_silent_track_is_refused_with_the_tracks_listed() -> TestResult {
    let workspace = Workspace::new()?;
    for named in ["Bruitages", "Titres"] {
        let (session, script, answer, _, _) =
            called(&workspace, json!({ "mute": [named] })).await?;
        let refused = refusal(&answer)?;
        assert_eq!(refused["code"], json!("unknown_mute_track"), "{refused}");
        let listed: Vec<&str> = refused["details"]["tracks"]
            .as_array()
            .ok_or("pistes absentes")?
            .iter()
            .filter_map(|track| track["name"].as_str())
            .collect();
        assert_eq!(listed, ["V1", "Voix", "Musique"]);
        assert_eq!(script.started(), 0, "rien n'a été mis en file");
        session.end().await?;
    }
    Ok(())
}

#[tokio::test]
async fn variants_queue_one_render_per_file_named_beside_the_output() -> TestResult {
    let workspace = Workspace::new()?;
    let variants = json!([{ "name": "sans_musique", "mute": ["Musique"] }, { "name": "voix" , "mute": ["V1", "Musique"] }]);
    let (mut session, script, answer, output, tracks) =
        called(&workspace, json!({ "variants": variants })).await?;
    let answer = success(&answer)?.clone();
    let renders = answer["renders"].as_array().ok_or("renders absent")?;
    let files: Vec<&str> = renders
        .iter()
        .filter_map(|render| render["output"].as_str())
        .collect();
    let dir = output.parent().ok_or("sans dossier")?;
    let expected: Vec<String> = ["ep12.mp4", "ep12.sans_musique.mp4", "ep12.voix.mp4"]
        .iter()
        .map(|name| dir.join(name).to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, expected);
    assert_eq!(renders[0]["render_id"], answer["render_id"]);
    assert_eq!(renders[1]["variant"], json!("sans_musique"));
    // Attendu, jamais lu tout de suite : la file prend chaque rendu sur
    // son fil, après la réponse.
    let mut silenced: Vec<Vec<TrackId>> = Vec::new();
    for rank in 0..3 {
        silenced.push(launched(&script, rank).await?.mixdown.silenced);
    }
    assert_eq!(
        silenced,
        [vec![], vec![tracks[2]], vec![tracks[0], tracks[2]]]
    );
    for render in renders {
        let id = render["render_id"].as_str().ok_or("render_id absent")?;
        until(&mut session, id, "done").await?;
    }
    session.end().await?;
    Ok(())
}

#[tokio::test]
async fn a_malformed_or_repeated_variant_name_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let cases = [
        json!([{ "name": "Sans Musique" }]),
        json!([{ "name": "" }]),
        json!([{ "name": "a" }, { "name": "a" }]),
    ];
    for variants in cases {
        let (session, script, answer, _, _) =
            called(&workspace, json!({ "variants": variants })).await?;
        assert_eq!(
            refusal(&answer)?["code"],
            json!("invalid_variant"),
            "{variants}"
        );
        assert_eq!(script.started(), 0);
        session.end().await?;
    }
    Ok(())
}

#[tokio::test]
async fn stems_are_one_wav_per_heard_track_that_is_not_silenced() -> TestResult {
    let workspace = Workspace::new()?;
    let (session, script, answer, output, tracks) =
        called(&workspace, json!({ "stems": true, "mute": ["Musique"] })).await?;
    let answer = success(&answer)?.clone();
    let dir = output.parent().ok_or("sans dossier")?;
    let stems: Vec<(&str, &str)> = answer["stems"]
        .as_array()
        .ok_or("stems absent")?
        .iter()
        .filter_map(|stem| Some((stem["name"].as_str()?, stem["output"].as_str()?)))
        .collect();
    let v1 = dir.join("ep12.stem.v1.wav");
    let voice = dir.join("ep12.stem.voix.wav");
    assert_eq!(
        stems,
        [
            ("V1", &*v1.to_string_lossy()),
            ("Voix", &*voice.to_string_lossy())
        ]
    );
    let received = launched(&script, 0).await?.mixdown;
    let wanted: Vec<TrackId> = received.stems.iter().map(|stem| stem.track).collect();
    assert_eq!(wanted, [tracks[0], tracks[1]]);
    session.end().await?;
    Ok(())
}

/// Une piste guide (SV-485) n'a pas de piste séparée : elle ne part à
/// aucun rendu, et la tâche ne la tait pas non plus, le rendu l'ignorant
/// déjà.
#[tokio::test]
async fn a_guide_track_gets_no_stem() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("episode.svarog");
    let tracks = project(&workspace, &path)?;
    let script = Arc::new(Script::default());
    let renderer = scripted(&script, Vec::new(), Outcome::Done(finished()?));
    let mut session = bench_opening(&workspace, renderer, &path).await?;
    script.release(8);
    let marked = json!({ "op": "set_track", "track": "Musique", "guide": true });
    success(&session.call("timeline_edit", marked).await?)?;
    let output = workspace.path().join("ep12.mp4");
    let asked = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p",
                        "stems": true });
    success(&session.call(START, asked).await?)?;
    let received = launched(&script, 0).await?.mixdown;
    let wanted: Vec<TrackId> = received.stems.iter().map(|stem| stem.track).collect();
    assert_eq!(wanted, [tracks[0], tracks[1]]);
    assert!(received.silenced.is_empty() && !received.audition);
    session.end().await?;
    Ok(())
}
