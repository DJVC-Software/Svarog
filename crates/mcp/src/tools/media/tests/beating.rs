//! `media_analyze`, op `beats` (SV-432) : le rythme de clics à 120 BPM
//! générés par `lavfi` dans le dossier de travail, lu par le protocole ;
//! une plage qui ne rend que ses instants ; le refus d'un média muet.

use super::*;

/// Clics à 120 BPM depuis 0,25 s, dix secondes, en WAV sous `dir`.
pub(super) fn clicks(dir: &Path) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let output = dir.join("clics.wav");
    let source = "aevalsrc=exprs='0.8*sin(2*PI*1000*t)*exp(-mod(t-0.25\\,0.5)/0.005)\
                  *gte(t\\,0.25)':s=48000:d=10";
    let status = process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
        .arg(&output)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg a refusé les clics : {status}").into());
    }
    Ok(Some(output))
}

/// La réponse de l'op `beats` sur les clics, avec `range` s'il est donné ;
/// `None` sur un poste sans ffmpeg.
async fn analyzed(range: Option<Value>) -> Result<Option<Value>, Box<dyn StdError>> {
    let workspace = Workspace::new()?;
    let Some(media) = clicks(workspace.path())? else {
        return Ok(None);
    };
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let mut params = json!({ "op": "beats", "media_id": id });
    if let Some(range) = range {
        params["range"] = range;
    }
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    Ok(Some(success(&result)?.clone()))
}

/// Vrai si l'instant affiché `shown` commence par `prefix` : les clics
/// tombent à quelques millièmes de leur instant, bien moins qu'une trame.
fn near(shown: &Value, prefix: &str) -> bool {
    shown.as_str().is_some_and(|at| at.starts_with(prefix))
}

#[tokio::test]
async fn clicks_at_120_bpm_give_their_tempo_beats_and_bars() -> TestResult {
    let Some(answer) = analyzed(None).await? else {
        return Ok(());
    };
    assert_eq!(answer["bpm"], json!(120.0), "{answer}");
    let beats = answer["beats"].as_array().ok_or("sans temps")?;
    assert!(beats.len() >= 18, "{answer}");
    assert!(near(&answer["beats_display"][1], "00:00:00.75"), "{answer}");
    assert!(
        beats[1].as_str().is_some_and(|at| at.contains('/')),
        "{answer}"
    );
    let bars = answer["bars"].as_array().map(Vec::len);
    assert_eq!(bars, Some(beats.len().div_ceil(4)), "{answer}");
    Ok(())
}

#[tokio::test]
async fn a_range_gives_only_the_beats_inside_it() -> TestResult {
    let range = json!({ "start": "2/1", "duration": "1/1" });
    let Some(answer) = analyzed(Some(range)).await? else {
        return Ok(());
    };
    // Deux temps entre 2 et 3 s : 2,25 et 2,75.
    let shown = answer["beats_display"].as_array().ok_or("sans affichage")?;
    assert_eq!(shown.len(), 2, "{answer}");
    assert!(
        near(&shown[0], "00:00:02.25") && near(&shown[1], "00:00:02.75"),
        "{answer}"
    );
    Ok(())
}

#[tokio::test]
async fn a_media_without_sound_has_no_beats() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let params = json!({ "op": "beats", "media_id": id });
    let result = session.call("media_analyze", params).await?;
    session.end().await?;
    assert_eq!(refusal(&result)?["code"], json!("unsupported"), "{result}");
    Ok(())
}

/// `pulse.at: "bars"` (SV-431) : la pulsation d'un clip sur les temps forts
/// du clip de musique, portés sur la piste à sa place. Les clics posés à
/// 1 s ont leurs temps forts à 0,25 s + 2 s·k de la source : 1,25 s,
/// 3,25 s… sur la piste.
///
/// Tue : des temps forts restés en temps du média, ou une pulsation vide.
#[tokio::test]
async fn a_pulse_on_bars_beats_on_the_bars_the_music_clip_plays() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(media) = clicks(workspace.path())? else {
        return Ok(());
    };
    let mut session = session(&workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Pulsation",
        "frame_rate": "25/1",
        "resolution": { "width": 1080, "height": 1920 },
        "tracks": [{ "kind": "audio", "name": "Musique" }],
    });
    success(&session.call("project_new", params).await?)?;
    let source = json!({ "path": media.to_string_lossy() });
    let placed = json!({ "op": "overwrite", "track": "Musique", "at": "1", "source": source });
    let done = success(&session.call("timeline_edit", placed).await?)?.clone();
    let clip = done["created_clip_ids"][0].clone();
    let pulse = json!({ "at": "bars", "music_clip_id": clip });
    let pulsed = json!({ "op": "set_clip", "clip_id": clip, "motion": { "pulse": pulse } });
    success(&session.call("timeline_edit", pulsed).await?)?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let read = success(&read)?;
    let shown = &read["clips"][0]["motion"]["pulse"]["at_display"];
    let shown = shown.as_array().ok_or("aucune pulsation")?;
    assert_eq!(shown.len(), 5, "{read}");
    assert!(
        near(&shown[0], "00:00:01.25") && near(&shown[1], "00:00:03.25"),
        "{read}"
    );
    assert_eq!(read["clips"][0]["motion"]["pulse"]["strength"], json!(4));
    Ok(())
}
