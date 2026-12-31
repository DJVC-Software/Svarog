//! Le critère du ticket, et ce que les deux outils refusent : sans projet,
//! hors schéma, et sur un historique vide.

use serde_json::json;

use super::*;

/// Le critère d'acceptation de SV-154 : trois opérations, trois pas en
/// arrière, et la timeline du départ.
///
/// La référence est une page lue **avant** les trois écritures, par
/// `timeline_inspect`, qui relit le domaine à neuf — jamais un littéral, et
/// jamais `history_position`, que `timeline_undo` vient d'écrire lui-même.
/// Le rang que la page porte depuis SV-269 en est retiré : c'est la
/// timeline qui revient, pas l'historique.
#[tokio::test]
async fn three_edits_then_undo_of_three_steps_restores_the_timeline_read_before_them() -> TestResult
{
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let before = testing::timeline_of(inspect(&mut session).await?)?;
    // Trois pistes de noms et de types différents : `timeline_inspect` les
    // distingue, et deux d'entre elles défaites ne rendraient pas la page.
    add_track(&mut session, "video", "V1").await?;
    add_track(&mut session, "audio", "A1").await?;
    add_track(&mut session, "text", "T1").await?;
    let after = testing::timeline_of(inspect(&mut session).await?)?;
    assert_ne!(after, before, "les trois opérations ont écrit");
    assert!(
        before["next_cursor"].is_null(),
        "la page lue est entière : {before}"
    );

    let undone = session.call(UNDO, json!({ "steps": 3 })).await?;
    assert_ne!(undone["isError"], json!(true), "{undone}");
    let response = structured(&undone)?;
    assert_eq!(response["history_position"], json!(0), "{response}");
    assert_eq!(response["redo_position"], json!(3), "{response}");

    assert_eq!(
        testing::timeline_of(inspect(&mut session).await?)?,
        before,
        "la timeline est celle du départ"
    );
    Ok(())
}

/// La pré-vérification a lieu sur `editor()`, hors de `command` : les refus
/// de ces outils sortent plats, là où un refus du domaine passé par
/// `timeline_edit` arrive niché sous `command`.
#[tokio::test]
async fn the_refusals_of_an_empty_history_are_flat_and_name_their_own_code() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    for (tool, code) in [(UNDO, "nothing_to_undo"), (REDO, "nothing_to_redo")] {
        let refused = session.call(tool, json!({})).await?;
        assert_eq!(refused["isError"], json!(true), "{tool} : {refused}");
        let body = structured(&refused)?;
        assert_eq!(body["code"], json!(code), "{tool} : {body}");
        assert!(
            body["details"]["source"].is_null(),
            "{tool} : refus niché sous `command` : {body}"
        );
    }
    Ok(())
}

/// Une écriture puis un défait épuisent l'un après l'autre : le code n'est
/// pas le même des deux côtés, et `too_many_steps` ne les remplace pas.
#[tokio::test]
async fn an_exhausted_history_refuses_by_the_code_of_its_own_side() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    add_track(&mut session, "video", "V1").await?;
    let refused = session.call(REDO, json!({})).await?;
    assert_eq!(
        structured(&refused)?["code"],
        json!("nothing_to_redo"),
        "rien n'a été défait : {refused}"
    );
    let undone = session.call(UNDO, json!({})).await?;
    assert_ne!(undone["isError"], json!(true), "{undone}");
    let refused = session.call(UNDO, json!({})).await?;
    assert_eq!(
        structured(&refused)?["code"],
        json!("nothing_to_undo"),
        "tout a été défait : {refused}"
    );
    Ok(())
}

#[tokio::test]
async fn the_two_tools_refuse_without_an_open_project_by_no_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    for tool in [UNDO, REDO] {
        let refused = session.call(tool, json!({ "steps": 1 })).await?;
        assert_eq!(refused["isError"], json!(true), "{tool} : {refused}");
        let body = structured(&refused)?;
        assert_eq!(body["code"], json!("no_project"), "{tool} : {body}");
    }
    Ok(())
}

#[tokio::test]
async fn a_step_count_out_of_schema_is_refused_by_the_router() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    for tool in [UNDO, REDO] {
        for arguments in [
            json!({ "steps": 0 }),
            json!({ "steps": -1 }),
            json!({ "steps": "trois" }),
            json!({ "bogus": 1 }),
        ] {
            let named = arguments.to_string();
            let refused = session.call(tool, arguments).await?;
            assert_eq!(
                refused["isError"],
                json!(true),
                "{tool} {named} : {refused}"
            );
            assert_eq!(
                structured(&refused)?["code"],
                json!("invalid_params"),
                "{tool} {named} : {refused}"
            );
        }
    }
    Ok(())
}
