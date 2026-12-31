//! `checks` par le protocole (SV-450), sur des projets que les tests
//! montent eux-mêmes, avec des sons générés par `ffmpeg -f lavfi`, et
//! mesurés sur le vrai rendu du son du montage par `ebur128`.
//!
//! **Le dialogue fautif** : deux pistes de voix, une réplique de la
//! seconde qui commence 0,12 s avant la fin de la première, un blanc de
//! 0,6 s avant la troisième, et une musique sous tout, sans ducking.
//! Chaque défaut s'y trouve une fois.
//!
//! **Le dialogue propre** : trois répliques sur une voix, bout à bout ou à
//! 0,2 s, une musique baissée de 12 dB sous elle — un ducking ne baisse
//! que sous une piste —, et des niveaux réglés pour la
//! cible : la voix, un sinus de lavfi poussé de 8 dB, se mesure vers
//! −14 LUFS une fois mélangée. Rien ne s'y trouve.

use std::path::{Path, PathBuf};

use crate::testing::{self, Machine, Session, Workspace};

use super::*;

/// Le gain de la voix générée : un sinus de lavfi, à −18 dBFS, mesuré
/// vers −22 LUFS seul ; 8 dB de plus le portent à la cible.
const VOICE_GAIN_DB: i32 = 8;

/// Un sinus de `seconds` secondes à `hertz`, poussé de `gain_db`, en WAV
/// sous `dir`.
pub(super) fn tone(
    ffmpeg: &Path,
    dir: &Path,
    (hertz, seconds, gain_db): (u32, u32, i32),
) -> Result<PathBuf, Box<dyn StdError>> {
    let out = dir.join(format!("sinus-{hertz}-{seconds}-{gain_db}.wav"));
    let status = std::process::Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!(
            "sine=frequency={hertz}:sample_rate=48000:duration={seconds}"
        ))
        .args(["-af", &format!("volume={gain_db}dB")])
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(format!("génération du sinus : {status}").into());
    }
    Ok(out)
}

/// Un projet ouvert à 25 i/s, ses pistes de voix, de musique et de
/// bruitages, et ce que `ops` y pose en un lot.
pub(super) async fn mounted(
    session: &mut Session,
    workspace: &Workspace,
    ops: Vec<Value>,
) -> TestResult {
    // Une piste vidéo, même vide : le rendu n'en fait pas sans elle.
    let mut tracks = vec![json!({ "kind": "video", "name": "Vidéo" })];
    let sounds = ["Voix A", "Voix B", "Musique"].iter();
    tracks.extend(sounds.map(|name| json!({ "kind": "audio", "name": name })));
    let project = json!({
        "path": workspace.path().join("mix.svarog").to_string_lossy(),
        "name": "Mix",
        "frame_rate": "25/1",
        "resolution": { "width": 1080, "height": 1920 },
        "tracks": tracks,
    });
    let created = session.call("project_new", project).await?;
    assert_ne!(created["isError"], json!(true), "{created}");
    let batch = session
        .call("timeline_edit", json!({ "op": "batch", "ops": ops }))
        .await?;
    assert_ne!(batch["isError"], json!(true), "{batch}");
    Ok(())
}

/// `overwrite` de `path` sur `track` à `at`, pour `duration`.
pub(super) fn laid(track: &str, at: &str, path: &Path, duration: &str) -> Value {
    json!({
        "op": "overwrite", "track": track, "at": at,
        "source": { "path": path.to_string_lossy(), "duration": duration },
    })
}

/// Les alertes du projet ouvert, par code.
async fn checked(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    let result = session
        .call("timeline_inspect", json!({ "checks": true }))
        .await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    Ok(result["structuredContent"].clone())
}

/// Les alertes de `response` qui portent `code`.
fn coded<'a>(response: &'a Value, code: &str) -> Vec<&'a Value> {
    let alerts = response["alerts"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    alerts
        .iter()
        .filter(|alert| alert["code"] == code)
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_defect_of_a_faulty_dialogue_is_found_once_with_its_dates() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 2, VOICE_GAIN_DB))?;
    let music = tone(machine.ffmpeg(), workspace.path(), (220, 6, -12))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    let ops = vec![
        laid("Voix A", "0.48", &voice, "1.52"),
        laid("Voix B", "1.88", &voice, "0.92"),
        laid("Voix A", "3.4", &voice, "1.6"),
        laid("Musique", "0", &music, "5"),
    ];
    mounted(&mut session, &workspace, ops).await?;
    let response = checked(&mut session).await?;
    session.end().await?;
    let overlap = coded(&response, "voice_overlap");
    assert_eq!(overlap.len(), 1, "{response}");
    assert_eq!(
        (&overlap[0]["start"], &overlap[0]["end"]),
        (&json!("1.88"), &json!("2"))
    );
    assert_eq!(overlap[0]["clip_ids"].as_array().map(Vec::len), Some(2));
    let gap = coded(&response, "dialogue_gap");
    assert_eq!(gap.len(), 1, "{response}");
    assert_eq!(
        (&gap[0]["start"], &gap[0]["end"]),
        (&json!("2.8"), &json!("3.4"))
    );
    let music = coded(&response, "music_not_ducked");
    assert_eq!(music.len(), 1, "{response}");
    assert_eq!(music[0]["drop_db"], json!(0));
    assert_eq!(
        (&music[0]["start"], &music[0]["end"]),
        (&json!("0.48"), &json!("5"))
    );
    assert!(response["integrated_lufs"].is_number(), "{response}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clean_dialogue_at_the_target_raises_nothing() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 2, VOICE_GAIN_DB))?;
    let music = tone(machine.ffmpeg(), workspace.path(), (220, 6, -12))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    let ops = vec![
        laid("Voix A", "0.4", &voice, "1.6"),
        laid("Voix A", "2", &voice, "1.4"),
        laid("Voix A", "3.6", &voice, "1.6"),
        laid("Musique", "0", &music, "5.6"),
        json!({
            "op": "set_track", "track": "Musique",
            "duck": { "under_track": "Voix A", "depth": 12 },
        }),
    ];
    mounted(&mut session, &workspace, ops).await?;
    let response = checked(&mut session).await?;
    session.end().await?;
    assert_eq!(response["alerts"], json!([]), "{response}");
    assert_eq!(response["count"], json!(0));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_quiet_mix_is_measured_off_target_on_its_render_and_a_raised_one_is_not() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let voice = tone(
        machine.ffmpeg(),
        workspace.path(),
        (440, 2, VOICE_GAIN_DB - 10),
    )?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    mounted(
        &mut session,
        &workspace,
        vec![laid("Voix A", "0", &voice, "2")],
    )
    .await?;
    let quiet = checked(&mut session).await?;
    let loudness = coded(&quiet, "loudness");
    assert_eq!(loudness.len(), 1, "{quiet}");
    assert_eq!(
        (&loudness[0]["start"], &loudness[0]["end"]),
        (&json!("0"), &json!("2"))
    );
    let lufs = loudness[0]["lufs"].as_f64().ok_or("lufs")?;
    assert!((-26.0..=-22.0).contains(&lufs), "{quiet}");
    // Dix décibels de plus, par le volume du clip (316 %) : la mesure suit
    // le rendu, pas le fichier posé.
    let page = session
        .call("timeline_inspect", json!({ "track": "Voix A" }))
        .await?;
    let clip = page["structuredContent"]["clips"][0]["id"].clone();
    let raise = json!({ "op": "set_clip", "clip_id": clip, "volume": 316 });
    let raised = session.call("timeline_edit", raise).await?;
    assert_ne!(raised["isError"], json!(true), "{raised}");
    let loud = checked(&mut session).await?;
    session.end().await?;
    assert_eq!(coded(&loud, "loudness"), Vec::<&Value>::new(), "{loud}");
    Ok(())
}

#[tokio::test]
async fn checks_refuse_a_page_parameter_and_thresholds_alone() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    for arguments in [
        json!({ "checks": true, "limit": 5 }),
        json!({ "checks": true, "chapters": true }),
        json!({ "thresholds": { "gap": "0.5" } }),
    ] {
        let result = session.call("timeline_inspect", arguments.clone()).await?;
        assert_eq!(result["isError"], json!(true), "{arguments}");
        assert_eq!(
            result["structuredContent"]["code"],
            json!("exclusive_params"),
            "{result}"
        );
    }
    session.end().await?;
    Ok(())
}
