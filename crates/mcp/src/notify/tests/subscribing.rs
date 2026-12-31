//! L'abonnement lui-même : sans lui rien n'arrive, il ne demande aucun
//! projet ouvert, il ne compte qu'une fois, il se retire, et il ne vaut que
//! pour l'adresse que le serveur sert.

use super::*;

/// Le quatrième critère de SV-276 : deux sessions qui ne se sont pas
/// abonnées, et qui appellent toutes deux des outils, n'apprennent rien de
/// leurs écritures. Chacune s'abonne ensuite, et seule l'écriture de
/// l'autre qui suit lui parvient.
///
/// Tue, mutations jouées : la session inscrite par son premier appel
/// d'outil.
#[tokio::test(start_paused = true)]
async fn a_session_that_did_not_subscribe_is_told_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = Session::serve(server.session());
    done(&mut window, "timeline_inspect", json!({})).await?;
    let fade = fade(&mut agent).await?;

    done(&mut agent, "timeline_edit", fade).await?;
    done(&mut window, "timeline_undo", json!({})).await?;
    subscribe(&mut window).await?;
    subscribe(&mut agent).await?;
    done(&mut agent, "timeline_redo", json!({})).await?;
    done(&mut window, "timeline_undo", json!({})).await?;
    window.notified(1).await?;
    agent.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);
    assert_eq!(updates(&mut agent).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// Désabonnée, une session n'apprend plus rien ; réabonnée, elle apprend
/// de nouveau, une fois par écriture.
///
/// Tue, mutations jouées : `resources/unsubscribe` qui ne retire rien.
#[tokio::test(start_paused = true)]
async fn an_unsubscribed_session_is_told_nothing_more() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;
    let fade = fade(&mut agent).await?;

    done(&mut agent, "timeline_edit", fade).await?;
    window.notified(1).await?;
    let left = window
        .ask("resources/unsubscribe", json!({ "uri": URI }))
        .await?;
    assert_eq!(left["result"], json!({}), "{left}");
    settled(&server, 0).await?;
    done(&mut agent, "timeline_undo", json!({})).await?;
    subscribe(&mut window).await?;
    done(&mut agent, "timeline_redo", json!({})).await?;
    window.notified(2).await?;
    assert_eq!(updates(&mut window).await?, 2);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// S'abonner deux fois ne fait pas recevoir deux fois : la session a une
/// place, et sa place un relais.
///
/// Tue, mutations jouées : un abonnement inscrit sous une place neuve à
/// chaque demande.
#[tokio::test(start_paused = true)]
async fn subscribing_twice_tells_once_per_write() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let mut window = subscribed(&server).await?;
    subscribe(&mut window).await?;
    assert_eq!(server.subscribed(), 1);
    let fade = fade(&mut agent).await?;

    done(&mut agent, "timeline_edit", fade).await?;
    done(&mut agent, "timeline_undo", json!({})).await?;
    window.notified(2).await?;
    assert_eq!(updates(&mut window).await?, 2);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// S'abonner ne demande aucun projet ouvert : la fenêtre s'abonne avant
/// que l'agent n'ouvre, et l'ouverture lui est dite, comme le changement
/// qu'elle est.
///
/// Tue, mutations jouées : l'abonnement refusé sans projet ouvert.
#[tokio::test(start_paused = true)]
async fn a_session_subscribed_before_any_project_is_told_the_opening() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&path)?;
    let server = testing::server(workspace.path())?;
    let mut window = subscribed(&server).await?;
    let mut agent = Session::serve(server.session());

    let params = json!({ "path": path.to_string_lossy() });
    done(&mut agent, "project_open", params).await?;
    window.notified(1).await?;
    assert_eq!(updates(&mut window).await?, 1);

    agent.end().await?;
    window.end().await?;
    Ok(())
}

/// Une adresse que le serveur ne sert pas est refusée à l'abonnement comme
/// au désabonnement, comme elle l'est à la lecture : `-32002`, sans être
/// recopiée. Le refus n'inscrit rien.
///
/// Tue, mutations jouées : l'adresse non vérifiée à l'abonnement ; non
/// vérifiée au désabonnement.
#[tokio::test(start_paused = true)]
async fn an_unknown_address_is_refused_to_subscribe_and_to_unsubscribe() -> TestResult {
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let mut window = Session::serve(server.session());
    let unknown = "svarog://project/elsewhere";

    for method in ["resources/subscribe", "resources/unsubscribe"] {
        let reply = window.ask(method, json!({ "uri": unknown })).await?;
        assert_eq!(reply["error"]["code"], json!(-32002), "{method} : {reply}");
        assert!(!reply.to_string().contains(unknown), "{method} : {reply}");
    }
    assert_eq!(server.subscribed(), 0);

    window.end().await?;
    Ok(())
}

/// Se désabonner sans l'être aboutit : il n'y a rien à retirer, et rien ne
/// l'est.
///
/// Tue, mutations jouées : le désabonnement qui retire toutes les places.
#[tokio::test(start_paused = true)]
async fn unsubscribing_without_a_subscription_succeeds_and_removes_no_one() -> TestResult {
    let workspace = Workspace::new()?;
    let server = testing::server(workspace.path())?;
    let window = subscribed(&server).await?;
    let mut other = Session::serve(server.session());

    let left = other
        .ask("resources/unsubscribe", json!({ "uri": URI }))
        .await?;
    assert_eq!(left["result"], json!({}), "{left}");
    assert_eq!(server.subscribed(), 1);

    other.end().await?;
    window.end().await?;
    Ok(())
}
