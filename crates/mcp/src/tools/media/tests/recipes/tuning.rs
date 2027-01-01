//! Ce que la carte « Généré par … » de la fenêtre demande d'une recette
//! (SV-513) : sa ligne au catalogue avant tout fichier, l'arrêt de sa
//! génération sans rien changer, et le retour à la recette d'avant par
//! l'historique, sans régénérer.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::*;

/// Le temps qu'une génération arrêtée met à lâcher son futur.
async fn stopped(fake: &Fake) {
    for _ in 0..100 {
        if fake.dropped.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// LE CRITÈRE : une recette jamais générée a sa ligne au catalogue, sans
/// fichier, à la durée de sa recette, avec son état et le nom de son
/// générateur.
#[tokio::test]
async fn a_never_generated_recipe_is_listed_with_its_state() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let id = imported_id(&session.call("media_import", curve(&json!({}))).await?)?;
    let listed = session.call("media_list", json!({})).await?;
    let listed = success(&listed)?.clone();
    session.end().await?;
    let row = &listed["media"][0];
    assert_eq!(row["id"], json!(id), "{listed}");
    assert_eq!(row["file_name"], Value::Null, "{row}");
    assert_eq!(row["duration"], json!("2/1"), "{row}");
    assert_eq!(row["generated"]["state"], json!("generating"), "{row}");
    assert_eq!(row["generated"]["title"], json!("Courbe"), "{row}");
    assert!(row["generated"]["elapsed"].is_number(), "{row}");
    Ok(())
}

/// LE CRITÈRE : annuler arrête le processus et garde la recette telle
/// qu'elle était demandée.
#[tokio::test]
async fn cancelling_stops_the_generation_and_keeps_the_recipe() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let posed = curve(&json!({ "title": "Loyers" }));
    let id = imported_id(&session.call("media_import", posed).await?)?;
    for _ in 0..100 {
        if fake.runs.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let cancel = json!({ "recipe": { "media_id": id, "cancel": true } });
    let answer = session.call("media_import", cancel).await?;
    let answer = success(&answer)?.clone();
    stopped(&fake).await;
    session.end().await?;
    assert_eq!(answer["cancelled"], json!(true), "{answer}");
    let generated = &answer["generated"];
    assert_eq!(generated["state"], json!("never_generated"), "{answer}");
    assert_eq!(generated["values"]["title"], json!("Loyers"), "{answer}");
    assert!(
        fake.dropped.load(Ordering::SeqCst),
        "le processus est arrêté"
    );
    Ok(())
}

/// Une annulation qui porte aussi une valeur est refusée : on ne sait pas
/// si l'appelant voulait l'arrêt ou le réglage.
#[tokio::test]
async fn cancelling_with_a_value_is_refused_naming_cancel() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let id = imported_id(&session.call("media_import", curve(&json!({}))).await?)?;
    let both = json!({ "recipe": { "media_id": id, "cancel": true, "values": { "points": 3 } } });
    let answer = session.call("media_import", both).await?;
    session.end().await?;
    let refused = refusal(&answer)?;
    assert_eq!(refused["code"], json!("invalid_params"), "{refused}");
    assert_eq!(refused["details"]["parameter"], json!("recipe.cancel"));
    Ok(())
}

/// LE CRITÈRE : défaire un réglage rend la recette d'avant et son fichier
/// du cache, sans relancer le générateur ; refaire rend celle d'après.
#[tokio::test]
async fn undoing_a_retuned_recipe_serves_its_cached_file_without_generating() -> TestResult {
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
    let undone = session.call("timeline_undo", json!({})).await?;
    let undone = success(&undone)?.clone();
    let before = settled(&mut session, &id).await?;
    session.call("timeline_redo", json!({})).await?;
    let after = settled(&mut session, &id).await?;
    session.end().await?;
    assert_eq!(undone["undone"], json!(["media_recipe"]), "{undone}");
    assert_eq!(
        before["generated"]["values"]["points"],
        json!(12),
        "{before}"
    );
    assert_eq!(before["generated"]["state"], json!("ready"), "{before}");
    assert_eq!(after["generated"]["values"]["points"], json!(20), "{after}");
    assert_eq!(after["generated"]["state"], json!("ready"), "{after}");
    assert_eq!(
        fake.runs.load(Ordering::SeqCst),
        2,
        "12 puis 20, rien de plus"
    );
    Ok(())
}

/// LE CRITÈRE : `media_list {generated: true}` ne garde que les médias
/// générés, chacun avec son état ; un média importé n'y est pas.
#[tokio::test]
async fn the_list_of_generated_media_leaves_imported_ones_out() -> TestResult {
    let workspace = Workspace::new()?;
    let Some(media) = fixture("sine-440-10s.wav")? else {
        return Ok(());
    };
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let imported = imported_id(&import(&mut session, &media).await?)?;
    let id = imported_id(&session.call("media_import", curve(&json!({}))).await?)?;
    let all = session.call("media_list", json!({})).await?;
    let all = success(&all)?.clone();
    let only = session
        .call("media_list", json!({ "generated": true }))
        .await?;
    let only = success(&only)?.clone();
    session.end().await?;
    assert_eq!(all["media"].as_array().map(Vec::len), Some(2), "{all}");
    let rows = only["media"].as_array().ok_or("media")?;
    assert_eq!(rows.len(), 1, "{only}");
    assert_eq!(rows[0]["id"], json!(id), "{only}");
    assert_ne!(rows[0]["id"], json!(imported));
    assert_eq!(rows[0]["generated"]["state"], json!("generating"), "{only}");
    Ok(())
}
