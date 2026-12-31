//! Ce que `media_import {recipe}` refuse ou arrête (SV-512) : une valeur
//! hors bornes, une extension non activée, une génération qu'une nouvelle
//! valeur remplace, un rendu qui attend une recette jamais générée.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::*;

/// LE CRITÈRE : une valeur hors bornes est refusée, son paramètre nommé,
/// et rien n'est posé.
#[tokio::test]
async fn a_value_out_of_bounds_is_refused_by_its_param() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let answer = session
        .call("media_import", curve(&json!({ "points": 80 })))
        .await?;
    session.end().await?;
    let refused = refusal(&answer)?;
    assert_eq!(refused["code"], json!("invalid_params"), "{refused}");
    assert_eq!(
        refused["details"]["parameter"],
        json!("recipe.values.points")
    );
    assert_eq!(fake.runs.load(Ordering::SeqCst), 0);
    Ok(())
}

/// Une extension que la fenêtre n'a pas activée ne génère rien.
#[tokio::test]
async fn a_generator_not_offered_is_refused_by_its_extension() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    *fake.offered.lock().unwrap_or_else(PoisonError::into_inner) = Err("inactive".into());
    let mut session = served(&workspace, &fake).await?;
    let answer = session.call("media_import", curve(&json!({}))).await?;
    session.end().await?;
    let refused = refusal(&answer)?;
    assert_eq!(refused["code"], json!("generator_unavailable"), "{refused}");
    assert_eq!(refused["details"]["extension"], json!("graphes"));
    Ok(())
}

/// LE CRITÈRE : une nouvelle valeur arrête la génération en cours.
#[tokio::test]
async fn a_new_value_stops_the_generation_in_flight() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let answer = session.call("media_import", curve(&json!({}))).await?;
    let id = imported_id(&answer)?;
    for _ in 0..100 {
        if fake.runs.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    session
        .call("media_import", tuned(&id, &json!({ "points": 30 })))
        .await?;
    for _ in 0..100 {
        if fake.dropped.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    session.end().await?;
    assert!(
        fake.dropped.load(Ordering::SeqCst),
        "la première génération est arrêtée"
    );
    Ok(())
}

/// LE CRITÈRE : un rendu dont un clip cite une recette jamais générée
/// est refusé, la recette nommée ; `media_info` la dit jamais générée.
#[tokio::test]
async fn a_render_waiting_for_a_recipe_is_refused_naming_it() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(Behaviour::Hang);
    let mut session = served(&workspace, &fake).await?;
    let mut params = curve(&json!({}));
    params["track"] = json!("Graphes");
    let answer = session.call("media_import", params).await?;
    let id = imported_id(&answer)?;
    let output = workspace.path().join("sortie.mp4");
    let render = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    let started = session.call("render_start", render).await?;
    let info = session
        .call("media_info", json!({ "media_id": id }))
        .await?;
    session.end().await?;
    let refused = refusal(&started)?;
    assert_eq!(refused["code"], json!("not_generated"), "{refused}");
    assert_eq!(refused["details"]["media_ids"], json!([id]));
    let generated = &success(&info)?["generated"];
    assert_eq!(generated["state"], json!("generating"), "{info}");
    assert_eq!(generated["regenerable"], json!(true));
    Ok(())
}
