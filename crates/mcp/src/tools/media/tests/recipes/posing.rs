//! Défaire et refaire la pose d'une recette (SV-518) : le média sort du
//! catalogue avec son clip, puis revient sous son identifiant avec le
//! fichier que sa clé a dans le cache, sans relancer le générateur.

use std::sync::atomic::Ordering;

use super::*;

/// Les identifiants que `media_list` montre.
async fn listed(session: &mut Session) -> Result<Vec<Value>, Box<dyn StdError>> {
    let listed = session.call("media_list", json!({})).await?;
    let listed = success(&listed)?.clone();
    Ok(listed["media"]
        .as_array()
        .map(|rows| rows.iter().map(|row| row["id"].clone()).collect())
        .unwrap_or_default())
}

/// LE CRITÈRE : défaire la pose et sa place retire le clip puis le média ;
/// les refaire les rend, servi du cache, sans générer une seconde fois.
#[tokio::test]
async fn undoing_a_pose_withdraws_the_media_and_redoing_it_serves_its_cache() -> TestResult {
    let workspace = Workspace::new()?;
    if !ffmpeg_installed() {
        return Ok(());
    }
    let fake = fake(Behaviour::Frames);
    let mut session = served(&workspace, &fake).await?;
    let mut params = curve(&json!({}));
    params["track"] = json!("Graphes");
    let id = imported_id(&session.call("media_import", params).await?)?;
    settled(&mut session, &id).await?;
    let undone = session.call("timeline_undo", json!({ "steps": 2 })).await?;
    let undone = success(&undone)?.clone();
    let gone = listed(&mut session).await?;
    session.call("timeline_redo", json!({ "steps": 2 })).await?;
    let back = settled(&mut session, &id).await?;
    let again = listed(&mut session).await?;
    session.end().await?;
    assert_eq!(undone["undone"][1], json!("media_recipe"), "{undone}");
    assert_eq!(gone, Vec::<Value>::new(), "le média est retiré");
    assert_eq!(again, [json!(id)], "il revient sous son identifiant");
    assert_eq!(back["generated"]["state"], json!("ready"), "{back}");
    assert_eq!(fake.runs.load(Ordering::SeqCst), 1, "une seule génération");
    Ok(())
}

/// Défaire la pose pendant la génération l'arrête : elle n'a plus de
/// média où atterrir.
#[tokio::test]
async fn undoing_a_pose_stops_its_generation() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    session.call("media_import", curve(&json!({}))).await?;
    for _ in 0..100 {
        if fake.runs.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    success(&session.call("timeline_undo", json!({})).await?)?;
    for _ in 0..100 {
        if fake.dropped.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    session.end().await?;
    assert!(
        fake.dropped.load(Ordering::SeqCst),
        "le processus est arrêté"
    );
    Ok(())
}

/// LE CRITÈRE : un fichier d'entrée sous le dossier du projet est gardé
/// relatif à lui, et le générateur le reçoit résolu (SV-518).
#[tokio::test]
async fn an_input_file_under_the_project_folder_is_kept_relative() -> TestResult {
    let workspace = Workspace::new()?;
    if !ffmpeg_installed() {
        return Ok(());
    }
    let data = workspace.path().join("donnees").join("prix.csv");
    std::fs::create_dir_all(data.parent().ok_or("sans dossier")?)?;
    std::fs::write(&data, "1,2\n")?;
    let fake = fake(Behaviour::Frames);
    let mut session = served(&workspace, &fake).await?;
    let posed = curve(&json!({ "data": data.to_string_lossy() }));
    let id = imported_id(&session.call("media_import", posed).await?)?;
    let info = settled(&mut session, &id).await?;
    session.end().await?;
    let generated = &info["generated"];
    assert_eq!(
        generated["values"]["data"],
        json!("donnees/prix.csv"),
        "{info}"
    );
    assert_eq!(generated["state"], json!("ready"), "{info}");
    let received = fake.data.lock().map_err(|_| "empoisonné")?.clone();
    assert_eq!(received, [json!(data.to_string_lossy())]);
    Ok(())
}

/// Les dossiers du cache des médias générés de `workspace`, par nom.
fn cached(workspace: &Workspace) -> Result<Vec<String>, Box<dyn StdError>> {
    let cache = workspace.path().join("projet.svarog.d/generated");
    let mut names: Vec<String> = std::fs::read_dir(cache)?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names)
}

/// LE CRITÈRE : rouvrir le projet efface le dossier d'une valeur quittée,
/// qu'aucune recette ne cite plus, et garde celui que le média sert.
#[tokio::test]
async fn reopening_erases_the_generated_folders_no_recipe_cites() -> TestResult {
    let workspace = Workspace::new()?;
    if !ffmpeg_installed() {
        return Ok(());
    }
    let fake = fake(Behaviour::Frames);
    let mut session = served(&workspace, &fake).await?;
    let id = imported_id(&session.call("media_import", curve(&json!({}))).await?)?;
    settled(&mut session, &id).await?;
    session
        .call("media_import", tuned(&id, &json!({ "points": 20 })))
        .await?;
    settled(&mut session, &id).await?;
    let before = cached(&workspace)?;
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;
    let path = workspace.path().join("projet.svarog");
    let opened = json!({ "path": path.to_string_lossy() });
    success(&session.call("project_open", opened).await?)?;
    let after = cached(&workspace)?;
    let info = settled(&mut session, &id).await?;
    session.end().await?;
    assert_eq!(before.len(), 2, "une valeur, un dossier : {before:?}");
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(before.contains(&after[0]));
    assert_eq!(info["generated"]["state"], json!("ready"), "{info}");
    Ok(())
}
