//! `add_sfx` (SV-476) par le protocole : un nom, un instant, et ce que la
//! timeline et le dossier du projet en gardent.
//!
//! La bibliothèque est générée pour de vrai, par le moteur : rien de
//! binaire n'est livré. L'import du fichier posé lance ffprobe.

use serde_json::{Value, json};

use crate::SfxLibrary;
use crate::testing::{self, Session, TestResult, Workspace};

use super::super::EDIT;

/// Une session sur un serveur qui a une bibliothèque, un projet ouvert.
async fn with_a_library(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    let library = SfxLibrary::new(workspace.path().join("lib"));
    let mut session = Session::serve(testing::server(workspace.path())?.with_sfx(library));
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Montage",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = session.call("project_new", params).await?;
    assert_ne!(opened["isError"], json!(true), "{opened}");
    Ok(session)
}

fn body(result: &Value) -> Result<&Value, Box<dyn std::error::Error>> {
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

async fn tracks(session: &mut Session) -> Result<Vec<Value>, Box<dyn std::error::Error>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    Ok(body(&read)?["tracks"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

#[tokio::test]
async fn a_sound_effect_by_name_lands_on_a_new_effects_track_at_the_instant() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let posed = session
        .call(
            EDIT,
            json!({ "op": "add_sfx", "name": "whoosh", "at": "2" }),
        )
        .await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    let tracks = tracks(&mut session).await?;
    let effects: Vec<&Value> = tracks.iter().filter(|t| t["name"] == "Bruitages").collect();
    assert_eq!(effects.len(), 1, "{tracks:?}");
    assert_eq!(effects[0]["kind"], json!("audio"), "{tracks:?}");
    let read = session.call("timeline_inspect", json!({})).await?;
    let clips = body(&read)?["clips"].as_array().ok_or("clips absents")?;
    assert_eq!(clips.len(), 1, "{read}");
    assert_eq!(clips[0]["position"], json!("2/1"), "{read}");
    assert_eq!(clips[0]["track_id"], effects[0]["track_id"], "{read}");
    let copies = std::fs::read_dir(workspace.path().join("bruitages"))?.count();
    assert_eq!(copies, 1);
    Ok(())
}

#[tokio::test]
async fn two_sound_effects_share_the_track_and_the_same_call_draws_the_same_variant() -> TestResult
{
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let call = json!({ "op": "add_sfx", "name": "boom", "at": "1" });
    for _ in 0..2 {
        let posed = session.call(EDIT, call.clone()).await?;
        assert_ne!(posed["isError"], json!(true), "{posed}");
    }
    let named = tracks(&mut session)
        .await?
        .iter()
        .filter(|track| track["name"] == "Bruitages")
        .count();
    assert_eq!(named, 1);
    // Même appel, même variante : une seule copie à côté du projet.
    let copies = std::fs::read_dir(workspace.path().join("bruitages"))?.count();
    assert_eq!(copies, 1);
    Ok(())
}

#[tokio::test]
async fn a_variant_rank_picks_that_file() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let call = json!({ "op": "add_sfx", "name": "pop", "at": "0", "variant": 2 });
    let posed = session.call(EDIT, call).await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    let names: Vec<String> = std::fs::read_dir(workspace.path().join("bruitages"))?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    assert_eq!(names, ["pop-2.wav"]);
    Ok(())
}

/// `snap: "frame"`, comme toute pose : un instant entre deux trames
/// tombe sur la plus proche, et la réponse le dit.
#[tokio::test]
async fn a_sound_effect_between_two_frames_lands_on_the_nearest_under_snap_frame() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let call = json!({ "op": "add_sfx", "name": "impact", "at": "1.01", "snap": "frame" });
    let posed = session.call(EDIT, call).await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    let read = session.call("timeline_inspect", json!({})).await?;
    let clips = body(&read)?["clips"].as_array().ok_or("clips absents")?;
    assert_eq!(clips[0]["position"], json!("1/1"), "{read}");
    Ok(())
}

/// `gain_db: -6` pose le clip à la moitié de l'amplitude, volume 50.
#[tokio::test]
async fn a_gain_in_db_becomes_the_clip_volume() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let call = json!({ "op": "add_sfx", "name": "ding", "at": "0", "gain_db": -6 });
    let posed = session.call(EDIT, call).await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    let read = session.call("timeline_inspect", json!({})).await?;
    let clip = &body(&read)?["clips"][0];
    assert_eq!(clip["volume"], json!(50), "{read}");
    Ok(())
}

#[tokio::test]
async fn an_unknown_name_is_refused_with_the_names_that_exist() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let refused = session
        .call(
            EDIT,
            json!({ "op": "add_sfx", "name": "tonnerre", "at": "0" }),
        )
        .await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let error = body(&refused)?;
    assert_eq!(error["code"], json!("unknown_sfx"), "{error}");
    let available = error["details"]["available"]
        .as_array()
        .ok_or("liste absente")?;
    assert!(available.contains(&json!("whoosh")), "{error}");
    Ok(())
}

#[tokio::test]
async fn a_variant_beyond_the_files_is_refused_and_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let call = json!({ "op": "add_sfx", "name": "click", "at": "0", "variant": 9 });
    let refused = session.call(EDIT, call).await?;
    assert_eq!(body(&refused)?["code"], json!("unknown_sfx"), "{refused}");
    assert!(tracks(&mut session).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_server_without_a_library_refuses_by_sfx_unavailable() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Montage",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    session.call("project_new", params).await?;
    let refused = session
        .call(EDIT, json!({ "op": "add_sfx", "name": "pop", "at": "0" }))
        .await?;
    assert_eq!(
        body(&refused)?["code"],
        json!("sfx_unavailable"),
        "{refused}"
    );
    Ok(())
}

/// Dans un lot, sur la piste « Bruitages » déjà là, deux bruitages se
/// posent en un pas, chacun à son rang.
#[tokio::test]
async fn two_sound_effects_in_a_batch_land_in_one_step() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let track = json!({ "op": "add_track", "kind": "audio", "name": "Bruitages" });
    session.call(EDIT, track).await?;
    let batch = json!({ "op": "batch", "ops": [
        { "op": "add_sfx", "name": "impact", "at": "1" },
        { "op": "add_sfx", "name": "pop", "at": "3", "gain_db": -3 },
    ]});
    let posed = session.call(EDIT, batch).await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    let created = body(&posed)?["created_clip_ids"]
        .as_array()
        .ok_or("ids absents")?;
    assert_eq!(created.len(), 2, "{posed}");
    Ok(())
}

/// Dans un lot sans piste « Bruitages », le refus nomme le rang, et rien
/// n'est écrit.
#[tokio::test]
async fn a_sound_effect_in_a_batch_without_its_track_is_refused_at_its_rank() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = with_a_library(&workspace).await?;
    let batch = json!({ "op": "batch", "ops": [
        { "op": "add_track", "kind": "video", "name": "V1" },
        { "op": "add_sfx", "name": "pop", "at": "0" },
    ]});
    let refused = session.call(EDIT, batch).await?;
    let error = body(&refused)?;
    assert_eq!(error["code"], json!("batch_failed"), "{error}");
    assert_eq!(error["details"]["index"], json!(1), "{error}");
    assert!(tracks(&mut session).await?.is_empty());
    Ok(())
}
