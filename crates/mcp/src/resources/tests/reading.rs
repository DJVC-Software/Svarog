//! Ce qu'une lecture porte, et ce qu'elle refuse.

use svarog_timeline::fixtures;

use super::*;

/// Le rang d'un historique vierge.
fn untouched() -> Value {
    json!({
        "history_position": 0, "redo_position": 0,
        "next_undo": null, "next_redo": null,
    })
}

/// Avant toute écriture, la lecture porte la timeline telle que le fichier
/// l'a écrite, champ pour champ, le rang d'un historique vierge et un
/// catalogue vide — et rien d'autre que ces six champs.
///
/// Tue, mutations jouées : un champ de plus, le chemin du projet ; le rang
/// imbriqué sous un champ à lui ; la timeline réduite à ses pistes.
#[tokio::test]
async fn before_any_edit_a_read_carries_the_timeline_as_the_file_wrote_it() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("trois.svarog");
    let timeline = fixtures::large(3)?;
    let as_written = serde_json::to_value(&timeline)?;
    testing::written(&path, "Trois", timeline)?;
    let server = testing::server(workspace.path())?;
    let mut session = opened(&server, &path).await?;
    let state = current(&mut session).await?;
    session.end().await?;
    let mut fields: Vec<&str> = state
        .as_object()
        .ok_or_else(|| format!("état qui n'est pas un objet : {state}"))?
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    let expected = [
        "history_position",
        "media",
        "next_redo",
        "next_undo",
        "redo_position",
        "timeline",
    ];
    assert_eq!(fields, expected);
    assert_eq!(state["timeline"], as_written);
    assert_eq!(rank(&state), untouched());
    assert_eq!(state["media"], json!([]));
    Ok(())
}

/// Le critère de SV-156 : la ressource change après un `timeline_edit`, et
/// le rang qu'elle porte change avec la timeline.
///
/// Tue, mutations jouées : la position figée à zéro ; le rang imbriqué ; la
/// timeline réduite à ses pistes, que le domaine ne relit pas.
#[tokio::test]
async fn a_read_follows_a_timeline_edit_its_rank_with_its_fade() -> TestResult {
    let workspace = Workspace::new()?;
    let (_server, mut session) = on_a_cut(&workspace).await?;
    let before = current(&mut session).await?;
    let params = fade(&mut session).await?;
    let posed = session.call("timeline_edit", params).await?;
    assert_ne!(posed["isError"], json!(true), "{posed}");
    let after = current(&mut session).await?;
    session.end().await?;
    assert_eq!((rank(&before), faded(&before)?), (untouched(), false));
    let posed = json!({
        "history_position": 1, "redo_position": 0,
        "next_undo": "set_transition", "next_redo": null,
    });
    assert_eq!((rank(&after), faded(&after)?), (posed, true));
    Ok(())
}

/// Une adresse que le serveur ne sert pas : `-32002`, introuvable, et
/// l'adresse n'est pas recopiée dans l'erreur, que `rmcp` journalise.
///
/// Tue, mutations jouées : l'adresse non vérifiée, servie comme celle du
/// projet ; l'adresse recopiée en `data`.
#[tokio::test]
async fn an_unknown_address_is_not_found_and_not_written_back() -> TestResult {
    let workspace = Workspace::new()?;
    let (_server, mut session) = on_a_cut(&workspace).await?;
    let other = "svarog://project/autre-7f3a";
    let reply = session
        .ask("resources/read", json!({ "uri": other }))
        .await?;
    session.end().await?;
    assert!(reply.get("result").is_none(), "{reply}");
    assert_eq!(reply["error"]["code"], json!(-32002), "{reply}");
    assert!(!reply["error"].to_string().contains("7f3a"), "{reply}");
    Ok(())
}

/// Sans projet ouvert, la lecture est introuvable, et porte en `data` le
/// refus que les outils rendent dans le même état, sous sa forme à trois
/// champs.
///
/// Tue, mutations jouées : le refus en `-32600` ; `data` réduit au
/// message.
#[tokio::test]
async fn without_an_open_project_the_read_carries_the_tools_no_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let reply = session.ask("resources/read", json!({ "uri": URI })).await?;
    let inspected = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert!(reply.get("result").is_none(), "{reply}");
    assert_eq!(reply["error"]["code"], json!(-32002), "{reply}");
    assert_eq!(reply["error"]["data"]["code"], "no_project", "{reply}");
    assert_eq!(
        reply["error"]["data"], inspected["structuredContent"],
        "{reply}"
    );
    assert_eq!(
        reply["error"]["message"], reply["error"]["data"]["message"],
        "{reply}"
    );
    Ok(())
}
