//! Ce que le serveur annonce des ressources, et ce que `resources/list`
//! rend.

use rmcp::ServerHandler;

use super::*;

/// `resources` est annoncé avec l'abonnement, que les notifications de
/// SV-276 tiennent, et sans `listChanged` : la liste ne change pas.
///
/// Tue, mutations jouées : la capacité retirée ; l'abonnement retiré du
/// constructeur ; `enable_resources_list_changed` ajouté.
#[test]
fn resources_are_announced_with_subscription_and_without_list_changes() -> TestResult {
    let workspace = Workspace::new()?;
    let info = testing::server(workspace.path())?.get_info();
    assert_eq!(
        serde_json::to_value(&info.capabilities.resources)?,
        json!({ "subscribe": true })
    );
    Ok(())
}

/// Un client du protocole 2026-07-28 découvre le serveur par
/// `server/discover`, et ses requêtes sont servies sans session : `rmcp`
/// lui refuse `resources/subscribe`. La découverte lui annonce donc les
/// ressources sans l'abonnement, que la lecture ne demande pas.
///
/// Tue, mutation jouée : la découverte par défaut de `rmcp`, qui recopie
/// les capacités d'une session, abonnement compris.
#[tokio::test]
async fn a_client_without_a_session_is_not_told_it_may_subscribe() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    let found = session
        .ask("server/discover", json!({ "_meta": meta }))
        .await?;
    let refused = session
        .ask("resources/subscribe", json!({ "uri": URI, "_meta": meta }))
        .await?;
    session.end().await?;
    assert_eq!(
        found["result"]["capabilities"]["resources"],
        json!({}),
        "{found}"
    );
    assert_eq!(refused["error"]["code"], json!(-32601), "{refused}");
    Ok(())
}

/// La ressource du projet est listée, seule, en JSON, sans qu'aucun projet
/// ne soit ouvert : la liste ne dépend d'aucun état, et c'est la lecture
/// qui refuse.
///
/// Tue, mutations jouées : la liste vide ; le type MIME omis.
#[tokio::test]
async fn the_project_resource_is_listed_alone_even_without_an_open_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let reply = session.ask("resources/list", json!({})).await?;
    session.end().await?;
    let listed = reply["result"]["resources"]
        .as_array()
        .ok_or_else(|| format!("liste absente : {reply}"))?;
    let [project] = listed.as_slice() else {
        return Err(format!("une seule ressource attendue : {reply}").into());
    };
    assert_eq!(project["uri"], URI, "{reply}");
    assert_eq!(project["mimeType"], "application/json", "{reply}");
    Ok(())
}
