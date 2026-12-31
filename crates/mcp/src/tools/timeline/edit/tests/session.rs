//! L'outil par le protocole : ce que le routeur refuse avant nous, et ce
//! que le service dit quand aucun projet n'est ouvert.
//!
//! Aucun média n'est importé : aucun processus n'est lancé, et ces tests
//! tournent sur un poste sans ffmpeg.

use serde_json::{Value, json};

use crate::testing::{self, CUT, Session, TestResult, Workspace, with_a_bare_cut};

use super::super::EDIT;

/// Une session sur le serveur de production, dans `workspace`.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Une session dont le projet est ouvert.
async fn opened(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    let mut session = session(workspace)?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Montage",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = session.call("project_new", params).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok(session)
}

/// Le contenu structuré d'un résultat, refus ou succès.
fn structured(result: &Value) -> Result<&Value, Box<dyn std::error::Error>> {
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// La liste des transitions que `timeline_inspect` rend de la session.
async fn transitions(session: &mut Session) -> Result<Value, Box<dyn std::error::Error>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    Ok(structured(&read)?["transitions"].clone())
}

/// Une session dont le projet ouvert porte la coupe de `simple_cut`.
async fn opened_on_a_cut(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    let path = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&path)?;
    let mut session = session(workspace)?;
    let opened = session
        .call("project_open", json!({ "path": path.to_string_lossy() }))
        .await?;
    assert_ne!(opened["isError"], json!(true), "{opened}");
    Ok(session)
}

/// Pose un `cross_fade` d'une demi-seconde sur la coupe, et rend les
/// transitions que la session relit ensuite.
async fn pose_a_fade(session: &mut Session) -> Result<Value, Box<dyn std::error::Error>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    let track = structured(&read)?["tracks"][0]["track_id"]
        .as_str()
        .ok_or_else(|| format!("piste absente : {read}"))?
        .to_owned();
    let posed = session
        .call(
            EDIT,
            json!({
                "op": "set_transition",
                "track_id": track,
                "at": CUT,
                "kind": "cross_fade",
                "duration": "1/2",
            }),
        )
        .await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    assert_eq!(structured(&posed)?["history_position"], json!(1), "{posed}");
    transitions(session).await
}

#[tokio::test]
async fn an_operation_on_an_open_project_is_written_and_read_back_by_inspect() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let added = session
        .call(
            EDIT,
            json!({ "op": "add_track", "kind": "audio", "name": "A1" }),
        )
        .await?;
    assert_ne!(added["isError"], json!(true), "{added}");
    let response = structured(&added)?;
    let created = response["created_track_ids"]
        .as_array()
        .ok_or("pistes créées absentes")?;
    assert_eq!(created.len(), 1, "{response}");
    assert_eq!(response["history_position"], json!(1), "{response}");

    // L'état n'est pas dans la réponse de l'écriture : il se relit.
    let read = session.call("timeline_inspect", json!({})).await?;
    let timeline = structured(&read)?;
    assert_eq!(timeline["tracks"][0]["track_id"], created[0], "{timeline}");
    assert_eq!(timeline["tracks"][0]["name"], json!("A1"), "{timeline}");
    Ok(())
}

#[tokio::test]
async fn an_operation_without_an_open_project_is_refused_by_no_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let refused = session
        .call(
            EDIT,
            json!({ "op": "add_track", "kind": "video", "name": "V1" }),
        )
        .await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert_eq!(structured(&refused)?["code"], json!("no_project"));
    Ok(())
}

#[tokio::test]
async fn a_refusal_of_the_domain_keeps_its_code_under_the_command_that_carried_it() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let refused = session
        .call(EDIT, json!({ "op": "remove_track", "track_id": "9999" }))
        .await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let body = structured(&refused)?;
    // Le service enveloppe ce que le domaine a refusé : l'agent lit
    // `command`, puis le code de ce qui a vraiment refusé.
    assert_eq!(body["code"], json!("command"), "{body}");
    assert_eq!(body["details"]["source"]["code"], json!("unknown_track"));
    assert_eq!(
        body["details"]["source"]["details"]["track"],
        json!("9999"),
        "{body}"
    );
    Ok(())
}

#[tokio::test]
async fn an_unknown_operation_and_an_unknown_field_are_refused_out_of_schema() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    for arguments in [
        json!({ "op": "teleport", "track_id": "0" }),
        json!({ "op": "add_track", "kind": "audio", "name": "A1", "bogus": 1 }),
        json!({ "op": "add_track", "kind": "hologramme", "name": "A1" }),
        json!({ "op": "add_track", "name": "A1" }),
        json!({ "op": "set_track", "track_id": "0", "muted": true, "speed": "2/1" }),
    ] {
        let named = arguments.to_string();
        let refused = session.call(EDIT, arguments).await?;
        assert_eq!(refused["isError"], json!(true), "{named} : {refused}");
        assert_eq!(
            structured(&refused)?["code"],
            json!("invalid_params"),
            "{named} : {refused}"
        );
    }
    Ok(())
}

/// Le second critère d'acceptation de SV-264, en session réelle : un fondu
/// posé par l'outil, relu, défait sous l'étiquette `set_transition`, puis
/// refait.
///
/// L'étiquette est celle que le domaine pose déjà (`EditKind::SetTransition`)
/// et que `history/kind.rs` traduit ; elle est ici le **mot même** que `op`
/// portait, ce qui est l'invariant de ce fichier-là. Renommer le bras, ou
/// atteindre la piste hors de l'`Editor`, fait tomber ce test : dans le
/// premier cas l'étiquette change, dans le second rien n'est enregistré et
/// `timeline_undo` défait l'écriture d'avant.
#[tokio::test]
async fn an_undo_names_the_fade_set_transition() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened_on_a_cut(&workspace).await?;
    let faded = pose_a_fade(&mut session).await?;
    assert_eq!(faded[0]["at"], json!("2/1"), "{faded}");
    assert_eq!(faded[0]["kind"], json!("cross_fade"), "{faded}");

    let undone = session.call("timeline_undo", json!({ "steps": 1 })).await?;
    assert_ne!(undone["isError"], json!(true), "{undone}");
    assert_eq!(
        structured(&undone)?["undone"],
        json!(["set_transition"]),
        "{undone}"
    );
    assert_eq!(transitions(&mut session).await?, json!([]));

    let redone = session.call("timeline_redo", json!({ "steps": 1 })).await?;
    assert_eq!(
        structured(&redone)?["redone"],
        json!(["set_transition"]),
        "{redone}"
    );
    assert_eq!(transitions(&mut session).await?, faded);
    session.end().await?;
    Ok(())
}

/// Le refus de frontière de `remove_transition` sort **niché**, comme tous
/// les autres refus d'écriture de cet outil.
///
/// La pré-lecture qui sépare la piste inventée de la coupe nue (`fade.rs`)
/// est faite *dans* la fermeture que `ProjectService::command` reçoit : son
/// `unknown_track` est donc enveloppé comme un refus du domaine, et l'agent
/// lit `code: "command"` puis `details.source.code`. `refusal()`
/// (`tests.rs`) appelle `apply` en direct et court-circuite le service : il
/// mesure le code nu, jamais celui que l'agent voit. Sans ce test-ci, la
/// prose pouvait annoncer un refus plat sans qu'aucune assertion la
/// contredise — et elle l'a fait.
///
/// C'est mot pour mot la forme que `remove_track` rend
/// (`a_refusal_of_the_domain_keeps_its_code_under_the_command_that_carried_it`),
/// et c'est la cohérence voulue : deux retraits de la même famille, un
/// seul gabarit de refus.
#[tokio::test]
async fn removing_a_fade_from_an_unknown_track_is_refused_under_the_command() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened_on_a_cut(&workspace).await?;
    let refused = session
        .call(
            EDIT,
            json!({ "op": "remove_transition", "track_id": "9999", "at": CUT }),
        )
        .await?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    let body = structured(&refused)?;
    assert_eq!(body["code"], json!("command"), "{body}");
    assert_eq!(
        body["details"]["source"]["code"],
        json!("unknown_track"),
        "{body}"
    );
    assert_eq!(
        body["details"]["source"]["details"]["track"],
        json!("9999"),
        "{body}"
    );
    session.end().await?;
    Ok(())
}
