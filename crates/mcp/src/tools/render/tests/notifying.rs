//! La progression notifiée : quand elle part, quand elle ne part pas, et
//! ce qu'elle porte.
//!
//! **L'ordre est mesuré par construction.** La session ne retient une
//! notification que tant qu'elle attend la réponse de la requête en cours
//! (`testing/session.rs`) : une notification lue après un appel est donc
//! une notification arrivée *avant* la réponse de cet appel. C'est la
//! condition que la spécification pose — un jeton ne vaut que pour une
//! requête vivante.

use std::sync::Arc;

use serde_json::{Value, json};

use crate::testing::{TestResult, Workspace};

use super::{
    CANCEL, Outcome, START, STATUS, Script, bench, finished, launched, measured, scripted, start,
    success, until,
};

/// Ce que le client met dans `_meta` pour demander à être tenu au courant.
const TOKEN: &str = "t-1";

/// Le `_meta` d'un appel qui porte un jeton.
fn with_token() -> Value {
    json!({ "progressToken": TOKEN })
}

/// Une interrogation qui porte un jeton, sur un rendu en cours déjà
/// mesuré, émet exactement une notification, adressée à ce jeton, portant
/// l'avancement que la file a mesuré et le total qui en fait une barre.
/// Sans `total`, l'inspector afficherait un indicateur indéterminé.
#[tokio::test]
async fn a_measured_render_polled_with_a_token_emits_one_progress_notification() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let id = start(&mut session, &workspace, "sortie.mp4").await?;
    until(&mut session, &id, "running").await?;
    // Les interrogations sans jeton n'ont rien émis : le compte part de
    // zéro, et ce qui suit est donc bien dû au jeton.
    assert!(session.notifications().is_empty());

    let polled = session
        .call_with_meta(STATUS, json!({ "render_id": id }), with_token())
        .await?;
    assert_eq!(success(&polled)?["renders"][0]["status"], json!("running"));

    let sent = session.notifications();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let notification = &sent[0];
    assert_eq!(
        notification["method"],
        json!("notifications/progress"),
        "{notification}"
    );
    let params = &notification["params"];
    assert_eq!(params["progressToken"], json!(TOKEN), "{params}");
    // L'avancement est celui que la file a mesuré, et pas un autre.
    assert_eq!(params["progress"], json!(43.0), "{params}");
    assert_eq!(params["total"], json!(100.0), "{params}");
    session.end().await?;
    Ok(())
}

/// Sans jeton, rien n'est notifié, et la réponse est la même : on
/// n'invente pas un destinataire que le client n'a pas nommé.
#[tokio::test]
async fn without_a_token_nothing_is_notified_and_the_reply_is_the_same() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let id = start(&mut session, &workspace, "sortie.mp4").await?;
    let bare = until(&mut session, &id, "running").await?;
    assert!(
        session.notifications().is_empty(),
        "sans jeton, rien ne part"
    );

    let polled = session
        .call_with_meta(STATUS, json!({ "render_id": id }), with_token())
        .await?;
    assert_eq!(session.notifications().len(), 1);
    assert_eq!(success(&polled)?["renders"][0], bare);
    session.end().await?;
    Ok(())
}

/// Trois cas où il n'y a rien à dire, et où zéro serait une mesure
/// inventée que le domaine a refusé d'écrire : un rendu en attente, une
/// liste — la progression de quel rendu serait-ce ? —, et un rendu
/// terminé, que la spécification veut qu'on cesse de suivre.
#[tokio::test]
async fn nothing_is_notified_for_a_queued_render_a_listing_or_a_terminal_one() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let held = start(&mut session, &workspace, "tenu.mp4").await?;
    let queued = start(&mut session, &workspace, "attente.mp4").await?;
    until(&mut session, &held, "running").await?;

    // En attente : aucun bloc, aucune mesure.
    session
        .call_with_meta(STATUS, json!({ "render_id": queued }), with_token())
        .await?;
    // Une liste, alors même qu'un rendu mesuré s'y trouve.
    session
        .call_with_meta(STATUS, json!({}), with_token())
        .await?;
    assert!(session.notifications().is_empty(), "rien à notifier ici");

    // Terminé : la file a sa mesure, mais le suivi est fini.
    session.call(CANCEL, json!({ "render_id": queued })).await?;
    script.release(1);
    until(&mut session, &held, "done").await?;
    session
        .call_with_meta(STATUS, json!({ "render_id": held }), with_token())
        .await?;
    assert!(
        session.notifications().is_empty(),
        "{:?}",
        session.notifications()
    );
    session.end().await?;
    Ok(())
}

/// Le cas qui distingue vraiment « une liste » de « un rendu nommé » :
/// une liste qui ne contient qu'un seul rendu, mesuré. Ne juger que le
/// nombre de lignes rendues les confondrait, et une liste d'un élément se
/// mettrait à notifier — c'est le rendu *nommé* qui autorise l'émission,
/// pas le fait qu'il n'y en ait qu'un.
#[tokio::test]
async fn a_listing_holding_exactly_one_measured_render_notifies_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let only = start(&mut session, &workspace, "seul.mp4").await?;
    let running = until(&mut session, &only, "running").await?;
    assert_eq!(running["progress"]["percent"], json!(43), "{running}");

    let listed = session
        .call_with_meta(STATUS, json!({}), with_token())
        .await?;
    // La liste porte bien l'unique rendu mesuré : ce n'est pas une page
    // vide qui explique le silence.
    let page = success(&listed)?;
    assert_eq!(page["renders"].as_array().map(Vec::len), Some(1), "{page}");
    assert_eq!(page["renders"][0]["progress"]["percent"], json!(43));
    assert!(
        session.notifications().is_empty(),
        "{:?}",
        session.notifications()
    );
    session.end().await?;
    Ok(())
}

/// La progression se lit par `render_status`, et la description de
/// `render_start` le dit désormais : un jeton posé sur le lancement n'émet
/// rien. Sans cette assertion, un client qui attache son jeton à l'appel
/// qui *lance* — la place naturelle — n'aurait que le silence pour
/// réponse, et rien n'aurait fixé ce silence.
#[tokio::test]
async fn a_token_on_render_start_emits_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let sortie = workspace.path().join("sortie.mp4");
    let started = session
        .call_with_meta(
            START,
            json!({ "output": sortie.to_string_lossy(), "preset": "youtube_1080p" }),
            with_token(),
        )
        .await?;
    success(&started)?;
    assert!(
        session.notifications().is_empty(),
        "{:?}",
        session.notifications()
    );
    // Et la progression, elle, se lit bien par l'autre outil.
    let id = started["structuredContent"]["render_id"]
        .as_str()
        .ok_or("render_id absent")?
        .to_owned();
    until(&mut session, &id, "running").await?;
    session
        .call_with_meta(STATUS, json!({ "render_id": id }), with_token())
        .await?;
    assert_eq!(session.notifications().len(), 1);
    session.end().await?;
    Ok(())
}

/// **Écart assumé à la spécification**, écrit à l'ADR 0007 § Progression :
/// une notification part par interrogation, sans mémoire de ce que le
/// jeton a déjà reçu. Deux interrogations d'un rendu dont l'avancement n'a
/// pas bougé émettent donc deux fois la même valeur, là où la
/// spécification veut que `progress` croisse.
///
/// Le test fixe cet écart plutôt que de le laisser flotter : le rendre
/// monotone en taisant la seconde ferait tomber ce test, et c'est
/// exactement la décision qu'il faudrait alors reprendre à l'ADR.
#[tokio::test]
async fn polling_twice_under_one_token_emits_the_same_value_twice() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let id = start(&mut session, &workspace, "sortie.mp4").await?;
    until(&mut session, &id, "running").await?;

    for _ in 0..2 {
        session
            .call_with_meta(STATUS, json!({ "render_id": id }), with_token())
            .await?;
    }
    let sent = session.notifications();
    assert_eq!(sent.len(), 2, "{sent:?}");
    for notification in sent {
        assert_eq!(notification["params"]["progressToken"], json!(TOKEN));
        assert_eq!(notification["params"]["progress"], json!(43.0));
    }
    session.end().await?;
    Ok(())
}

/// Le second visage du même écart : un jeton que le client repose sur un
/// autre rendu porte la mesure de *ce* rendu, fût-elle inférieure. Rien
/// n'attache un jeton à un rendu, et l'outil n'en invente pas le lien.
#[tokio::test]
async fn a_token_reused_on_a_second_render_carries_that_renders_own_measure() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(90)?], Outcome::Done(finished()?)),
    )
    .await?;
    let first = start(&mut session, &workspace, "premier.mp4").await?;
    until(&mut session, &first, "running").await?;
    session
        .call_with_meta(STATUS, json!({ "render_id": first }), with_token())
        .await?;
    script.release(1);
    until(&mut session, &first, "done").await?;

    let second = start(&mut session, &workspace, "second.mp4").await?;
    until(&mut session, &second, "running").await?;
    // La file ne garde que le dernier bloc : celui-ci redescend le second
    // rendu à dix pour cent.
    launched(&script, 1).await?;
    script.measure(1, measured(10)?)?;
    session
        .call_with_meta(STATUS, json!({ "render_id": second }), with_token())
        .await?;

    let sent = session.notifications();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0]["params"]["progress"], json!(90.0), "{:?}", sent[0]);
    // Sous le même jeton, et en baisse : c'est l'écart, mesuré.
    assert_eq!(sent[1]["params"]["progressToken"], json!(TOKEN));
    assert_eq!(sent[1]["params"]["progress"], json!(10.0), "{:?}", sent[1]);
    session.end().await?;
    Ok(())
}
