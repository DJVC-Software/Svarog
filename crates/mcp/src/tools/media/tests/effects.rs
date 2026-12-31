//! Les bruitages par le protocole (SV-476) : `media_list` les nomme avec
//! leurs variantes, et `add_sfx` aimanté au temps pose le bruitage sur un
//! temps de la musique, comme une coupe.

use super::beating::clicks;
use super::*;
use crate::SfxLibrary;

/// Une session sur un serveur qui a une bibliothèque sous `lib/`.
fn library_session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let library = SfxLibrary::new(workspace.path().join("lib"));
    Ok(Session::serve(
        testing::server(workspace.path())?.with_sfx(library),
    ))
}

/// LE CRITÈRE : sans projet ouvert, `media_list {library: "sfx"}` rend
/// les quinze noms et leurs variantes, dans l'ordre où `variant` les compte.
#[tokio::test]
async fn the_sfx_library_lists_its_names_and_variants() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = library_session(&workspace)?;
    let listed = session
        .call("media_list", json!({ "library": "sfx" }))
        .await?;
    session.end().await?;
    let sounds = success(&listed)?["sounds"]
        .as_array()
        .ok_or("sounds absent")?;
    let names: Vec<&str> = sounds
        .iter()
        .filter_map(|sound| sound["name"].as_str())
        .collect();
    assert_eq!(names.len(), 15, "{names:?}");
    let whoosh = sounds
        .iter()
        .find(|sound| sound["name"] == "whoosh")
        .ok_or("whoosh absent")?;
    assert_eq!(whoosh["variants"], json!(4), "{whoosh}");
    assert_eq!(whoosh["files"][1], json!("whoosh-2.wav"), "{whoosh}");
    Ok(())
}

/// LE CRITÈRE : un bruitage demandé à 1,93 s, aimanté au temps de clics à
/// 120 BPM, tombe à 2 s.
#[tokio::test]
async fn a_sound_effect_snapped_to_the_beat_falls_on_it() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(media) = clicks(workspace.path())? else {
        return Ok(());
    };
    let mut session = library_session(&workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Aimant",
        "frame_rate": "25/1",
        "resolution": { "width": 1080, "height": 1920 },
        "tracks": [{ "kind": "audio", "name": "Musique" }],
    });
    success(&session.call("project_new", params).await?)?;
    let source = json!({ "path": media.to_string_lossy(), "start": "0.25" });
    let music = json!({ "op": "overwrite", "track": "Musique", "at": "0", "source": source });
    success(&session.call("timeline_edit", music).await?)?;
    let sfx = json!({ "op": "add_sfx", "name": "boom", "at": "1.93", "snap": "beat" });
    let posed = session.call("timeline_edit", sfx).await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_eq!(success(&posed)?["snapped"][0]["at"], json!("2"), "{posed}");
    let tracks = success(&read)?["tracks"]
        .as_array()
        .ok_or("pistes absentes")?
        .clone();
    let effects = tracks
        .iter()
        .find(|t| t["name"] == "Bruitages")
        .ok_or("pas de piste")?;
    let clips = success(&read)?["clips"]
        .as_array()
        .ok_or("clips absents")?
        .clone();
    let posed = clips
        .iter()
        .find(|c| c["track_id"] == effects["track_id"])
        .ok_or("rien posé")?;
    assert_eq!(posed["position"], json!("2/1"), "{read}");
    Ok(())
}
