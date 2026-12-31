//! `media_import {sfx_library}` par le protocole (SV-489) : un dossier de
//! sons tirés de `lavfi` rangé sous un nom, puis posé par `add_sfx`.

use super::*;
use crate::SfxLibrary;

/// Un dossier `pack/` sous `dir` : un la d'une demi-seconde entouré de
/// silence, et une note qui n'est pas un son ; `None` sans ffmpeg.
fn pack(dir: &Path) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let pack = dir.join("pack");
    std::fs::create_dir_all(&pack)?;
    let source = "aevalsrc='if(between(t,1,1.5),0.5*sin(2*PI*440*t),0)':s=48000:d=3";
    let status = process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
        .arg(pack.join("Porte Bois.wav"))
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg a refusé le son : {status}").into());
    }
    std::fs::write(pack.join("notes.txt"), "pas un son")?;
    Ok(Some(pack))
}

/// Une session sur un serveur qui a une bibliothèque sous `lib/`.
fn library_session(workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let library = SfxLibrary::new(workspace.path().join("lib"));
    Ok(Session::serve(
        testing::server(workspace.path())?.with_sfx(library),
    ))
}

/// LE CRITÈRE : sans projet ouvert, le dossier est rangé sous `porte` ;
/// la réponse dit la variante, sa durée et la crête de sa source, et la
/// note refusée avec sa raison.
#[tokio::test]
async fn a_folder_is_shelved_under_a_name_with_its_refusals() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(pack) = pack(workspace.path())? else {
        return Ok(());
    };
    let mut session = library_session(&workspace)?;
    let asked = json!({ "sfx_library": { "dir": pack.to_string_lossy(), "name": "porte" } });
    let result = session.call("media_import", asked).await?;
    session.end().await?;
    let answer = success(&result)?;
    let kept = &answer["shelved"][0];
    assert_eq!(kept["variant"], json!(1), "{answer}");
    assert_eq!(
        kept["file_name"],
        json!("porte-001-porte-bois.wav"),
        "{answer}"
    );
    assert_eq!(kept["source_file"], json!("Porte Bois.wav"), "{answer}");
    assert_eq!(kept["source_peak_db"], json!(-6.0), "{answer}");
    assert_eq!(
        answer["declined"][0]["source_file"],
        json!("notes.txt"),
        "{answer}"
    );
    Ok(())
}

/// LE CRITÈRE : `add_sfx {name, variant}` pose la variante rangée comme
/// un son généré, copiée à côté du projet.
#[tokio::test]
async fn add_sfx_lays_the_shelved_variant() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(pack) = pack(workspace.path())? else {
        return Ok(());
    };
    let mut session = library_session(&workspace)?;
    let asked = json!({ "sfx_library": { "dir": pack.to_string_lossy(), "name": "impact" } });
    let shelved = session.call("media_import", asked).await?;
    let variant = success(&shelved)?["shelved"][0]["variant"].clone();
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Bruitages",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    let call = json!({ "op": "add_sfx", "name": "impact", "at": "1", "variant": variant });
    let posed = session.call("timeline_edit", call).await?;
    session.end().await?;
    success(&posed)?;
    // `impact` est aussi un nom généré : la variante rangée vient après
    // ses quatre générées.
    assert_eq!(variant, json!(5), "{shelved}");
    let copies: Vec<String> = std::fs::read_dir(workspace.path().join("bruitages"))?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    assert_eq!(copies, ["impact-001-porte-bois.wav"]);
    Ok(())
}

/// Un dossier hors des racines est refusé avant d'être lu.
#[tokio::test]
async fn a_folder_outside_the_roots_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = library_session(&workspace)?;
    let asked = json!({ "sfx_library": { "dir": "/nonexistent/pack", "name": "porte" } });
    let result = session.call("media_import", asked).await?;
    session.end().await?;
    assert_eq!(
        refusal(&result)?["code"],
        json!("path_outside_roots"),
        "{result}"
    );
    Ok(())
}

/// Ranger n'importe pas : une pose demandée avec est refusée.
#[tokio::test]
async fn a_placement_with_sfx_library_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = library_session(&workspace)?;
    let dir = workspace.path().to_string_lossy().into_owned();
    let asked = json!({ "sfx_library": { "dir": dir, "name": "porte" }, "track": "Voix" });
    let result = session.call("media_import", asked).await?;
    session.end().await?;
    let refused = refusal(&result)?;
    assert_eq!(refused["details"]["parameter"], json!("track"), "{result}");
    Ok(())
}

/// Un nom avec des espaces ou des majuscules est refusé.
#[tokio::test]
async fn a_name_out_of_the_rule_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = library_session(&workspace)?;
    let dir = workspace.path().to_string_lossy().into_owned();
    let asked = json!({ "sfx_library": { "dir": dir, "name": "Porte Bois" } });
    let result = session.call("media_import", asked).await?;
    session.end().await?;
    let refused = refusal(&result)?;
    assert_eq!(
        refused["details"]["parameter"],
        json!("sfx_library.name"),
        "{result}"
    );
    Ok(())
}
