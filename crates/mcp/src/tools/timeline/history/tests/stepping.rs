//! Le compte de pas : ce qui est rendu, dans quel ordre, ce qui est refusé
//! entier, et le défaut que le schéma publie.

use serde_json::json;

use super::*;

/// Trois écritures dont deux se distinguent : une piste vidéo, une piste
/// son, puis le retrait de la seconde.
async fn three_writes(session: &mut Session) -> Result<(), Box<dyn std::error::Error>> {
    add_track(session, "video", "V1").await?;
    let audio = add_track(session, "audio", "A1").await?;
    remove_track(session, &audio).await?;
    Ok(())
}

#[tokio::test]
async fn undo_returns_one_name_per_step_most_recent_first() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    three_writes(&mut session).await?;
    let undone = session.call(UNDO, json!({ "steps": 3 })).await?;
    assert_ne!(undone["isError"], json!(true), "{undone}");
    let response = structured(&undone)?;
    assert_eq!(
        walked(response, "undone"),
        ["remove_track", "add_track", "add_track"],
        "le plus récent d'abord : {response}"
    );
    assert_eq!(response["history_position"], json!(0), "{response}");
    Ok(())
}

/// L'ordre des deux sens est le même règle et deux lectures contraires :
/// les noms sortent dans l'ordre où le parcours les rencontre, et refaire
/// rejoue de la plus anciennement défaite à la plus récente — l'inverse de
/// ce que `timeline_undo` rend.
#[tokio::test]
async fn redo_returns_its_names_under_redone_in_the_order_it_replays_them() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    three_writes(&mut session).await?;
    session.call(UNDO, json!({ "steps": 3 })).await?;
    let redone = session.call(REDO, json!({ "steps": 3 })).await?;
    assert_ne!(redone["isError"], json!(true), "{redone}");
    let response = structured(&redone)?;
    assert_eq!(
        walked(response, "redone"),
        ["add_track", "add_track", "remove_track"],
        "la plus anciennement défaite d'abord : {response}"
    );
    // Le champ de l'autre sens est absent, non vide (`report.rs`).
    assert!(response["undone"].is_null(), "{response}");
    Ok(())
}

#[tokio::test]
async fn too_many_steps_is_refused_whole_and_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    add_track(&mut session, "video", "V1").await?;
    add_track(&mut session, "audio", "A1").await?;
    let before = inspect(&mut session).await?;

    let refused = session.call(UNDO, json!({ "steps": 3 })).await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let body = structured(&refused)?;
    assert_eq!(body["code"], json!("too_many_steps"), "{body}");
    // Un nombre JSON, non une chaîne : ce n'est pas un identifiant.
    assert_eq!(body["details"]["available"], json!(2), "{body}");
    assert_eq!(body["details"]["parameter"], json!("steps"), "{body}");
    assert_eq!(
        inspect(&mut session).await?,
        before,
        "un refus n'a défait aucun pas"
    );

    // Le compte disponible est admis : la borne est stricte, non un `>=`.
    let undone = session.call(UNDO, json!({ "steps": 2 })).await?;
    assert_ne!(undone["isError"], json!(true), "{undone}");
    assert_eq!(structured(&undone)?["history_position"], json!(0));
    Ok(())
}

#[tokio::test]
async fn a_redo_beyond_what_was_undone_is_refused_and_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    three_writes(&mut session).await?;
    session.call(UNDO, json!({ "steps": 3 })).await?;
    let before = inspect(&mut session).await?;

    let refused = session.call(REDO, json!({ "steps": 4 })).await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let body = structured(&refused)?;
    assert_eq!(body["code"], json!("too_many_steps"), "{body}");
    // Trois à refaire, zéro à défaire : une garde écrite contre
    // `history_position` refuserait un refait pourtant légal.
    assert_eq!(body["details"]["available"], json!(3), "{body}");
    assert_eq!(inspect(&mut session).await?, before, "rien n'a été refait");
    Ok(())
}

#[tokio::test]
async fn redo_puts_back_exactly_what_undo_removed() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let empty = testing::timeline_of(inspect(&mut session).await?)?;
    three_writes(&mut session).await?;
    assert_ne!(testing::timeline_of(inspect(&mut session).await?)?, empty);
    let written = inspect(&mut session).await?;

    session.call(UNDO, json!({ "steps": 3 })).await?;
    assert_eq!(testing::timeline_of(inspect(&mut session).await?)?, empty);
    let redone = session.call(REDO, json!({ "steps": 3 })).await?;
    assert_ne!(redone["isError"], json!(true), "{redone}");
    // La page entière, rang compris : refaire tout rend aussi l'historique
    // d'avant les retours.
    assert_eq!(
        inspect(&mut session).await?,
        written,
        "les mêmes pistes, sous les mêmes identifiants"
    );
    assert_eq!(structured(&redone)?["redo_position"], json!(0));
    Ok(())
}

/// Le défaut appliqué est celui que le schéma publie, et il vaut un pas :
/// quatre écritures, un appel sans `steps`, et il reste trois à défaire.
/// L'absence et `null` valent la même chose (ADR 0007).
#[tokio::test]
async fn an_absent_or_null_step_count_walks_exactly_one_entry() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    for name in ["V1", "V2", "V3", "V4"] {
        add_track(&mut session, "video", name).await?;
    }
    for (rank, arguments) in [json!({}), json!({ "steps": null })]
        .into_iter()
        .enumerate()
    {
        let named = arguments.to_string();
        let undone = session.call(UNDO, arguments).await?;
        assert_ne!(undone["isError"], json!(true), "{named} : {undone}");
        let response = structured(&undone)?;
        assert_eq!(
            walked(response, "undone"),
            ["add_track"],
            "{named} : {response}"
        );
        assert_eq!(response["history_position"], json!(3 - rank), "{response}");
        assert_eq!(response["redo_position"], json!(rank + 1), "{response}");
    }
    Ok(())
}

/// Une opération qui n'écrit rien ne pousse pas de pas : `steps` compte des
/// entrées d'historique, non des appels.
#[tokio::test]
async fn the_step_count_counts_entries_not_calls() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let video = add_track(&mut session, "video", "V1").await?;
    // Le même retrait deux fois : le second est refusé par le domaine, qui
    // n'écrit rien et ne pousse aucun pas.
    remove_track(&mut session, &video).await?;
    let again = session
        .call(EDIT, json!({ "op": "remove_track", "track_id": video }))
        .await?;
    assert_eq!(again["isError"], json!(true), "{again}");

    let refused = session.call(UNDO, json!({ "steps": 3 })).await?;
    assert_eq!(
        structured(&refused)?["details"]["available"],
        json!(2),
        "trois appels, deux entrées : {refused}"
    );
    Ok(())
}

/// La durée traverse le protocole sous les deux formes de l'ADR 0007,
/// comme celle de `timeline_edit` : une réponse perdue se rattrape sur le
/// résumé que chaque écriture rend.
///
/// Seule leur **présence** est gardée ici : aucune session sans ffmpeg ne
/// bâtit une timeline de durée non nulle, et la valeur attendue serait
/// celle de tous les états atteignables. Que ce soit la durée d'après le
/// parcours, et non une constante, est éprouvé dans `carried.rs`, sur un
/// éditeur qui porte des clips.
#[tokio::test]
async fn the_response_carries_the_duration_under_both_forms() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    add_track(&mut session, "video", "V1").await?;
    let undone = session.call(UNDO, json!({})).await?;
    let response = structured(&undone)?;
    assert!(response["duration"].is_string(), "{response}");
    assert!(response["duration_display"].is_string(), "{response}");
    Ok(())
}
