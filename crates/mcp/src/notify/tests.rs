//! Ce qu'une session abonnée apprend des appels des autres (SV-276), par
//! le protocole, chaque session servie par son propre
//! `SvarogServer::session` : à qui une écriture est dite (`crossing.rs`) ;
//! ce qui ne dit rien (`silence.rs`) ; l'abonnement lui-même
//! (`subscribing.rs`) ; ce que le registre garde, et ce qu'un abonné mort
//! ou bloqué coûte à l'écriture (`registry.rs`) ; le bail (`lease.rs`) ; le
//! rythme du relais (`pacing.rs`).
//!
//! **Une absence ne s'attend pas, elle se compte.** Ce qui doit se taire
//! est suivi d'une écriture qui doit parler ; l'épreuve attend la
//! notification de celle-ci, puis compte tout ce que la session a reçu.
//! Une notification de trop, venue de ce qui devait se taire, a pu être
//! retenue par le rythme du relais, au plus un quart de seconde : le
//! compte attend d'abord une seconde, puis suit un `ping`, dont la réponse
//! arrive après ce que le serveur avait déjà envoyé.
//!
//! **L'horloge de tokio est arrêtée** dès le départ de chaque épreuve : elle
//! n'avance que quand plus rien n'est prêt sur l'exécuteur, jusqu'à la
//! prochaine échéance. La seconde du compte et le rythme du relais passent
//! donc sans être attendus, et le bail s'éprouve en l'avançant d'un coup
//! (`lease.rs`).
//!
//! **L'adresse est écrite ici en toutes lettres**, jamais importée : une
//! épreuve qui lirait la constante du code suivrait une adresse renommée
//! des deux côtés à la fois.

use std::error::Error as StdError;
use std::time::Duration;

use serde_json::{Value, json};

use crate::server::SvarogServer;
use crate::testing::{self, CUT, Session, TestResult, Workspace, with_a_bare_cut};

mod crossing;
mod lease;
mod pacing;
mod registry;
mod silence;
mod subscribing;

/// L'adresse de la ressource du projet ouvert.
const URI: &str = "svarog://project/current";

/// Ce qu'une épreuve attend que le registre arrive au compte voulu.
const PATIENCE: Duration = Duration::from_secs(10);

/// Le serveur sur la coupe nue de [`with_a_bare_cut`], et la session de
/// l'agent, servie à part, qui l'y a ouverte.
async fn on_a_cut(workspace: &Workspace) -> Result<(SvarogServer, Session), Box<dyn StdError>> {
    let path = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&path)?;
    let server = testing::server(workspace.path())?;
    let mut agent = Session::serve(server.session());
    let opened = agent
        .call("project_open", json!({ "path": path.to_string_lossy() }))
        .await?;
    success(&opened)?;
    Ok((server, agent))
}

/// Une session neuve de `server`, abonnée.
async fn subscribed(server: &SvarogServer) -> Result<Session, Box<dyn StdError>> {
    let mut session = Session::serve(server.session());
    subscribe(&mut session).await?;
    Ok(session)
}

/// Abonne `session` à la ressource du projet.
async fn subscribe(session: &mut Session) -> Result<(), Box<dyn StdError>> {
    let reply = session
        .ask("resources/subscribe", json!({ "uri": URI }))
        .await?;
    if reply["result"] != json!({}) {
        return Err(format!("abonnement refusé : {reply}").into());
    }
    Ok(())
}

/// Les paramètres de `timeline_edit` qui posent un fondu d'une
/// demi-seconde sur la coupe, sa piste lue par `session`.
async fn fade(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    let page = session.call("timeline_inspect", json!({})).await?;
    let track = success(&page)?["tracks"][0]["track_id"].clone();
    if !track.is_string() {
        return Err(format!("piste absente : {page}").into());
    }
    Ok(json!({
        "op": "set_transition",
        "track_id": track,
        "at": CUT,
        "kind": "cross_fade",
        "duration": "1/2",
    }))
}

/// Les paramètres de `timeline_edit` qui retirent le fondu que `fade`
/// pose : de quoi écrire sans fin, posé puis retiré.
fn removal(fade: &Value) -> Value {
    let mut removal = fade.clone();
    removal["op"] = json!("remove_transition");
    if let Some(fields) = removal.as_object_mut() {
        fields.remove("kind");
        fields.remove("duration");
    }
    removal
}

/// Le contenu de l'appel `tool` de `session`, qui doit aboutir.
async fn done(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    Ok(success(&result)?.clone())
}

/// Le contenu structuré d'un appel qui a abouti.
fn success(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] == json!(true) {
        return Err(format!("refus inattendu : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Combien de `notifications/resources/updated` `session` a reçues, une
/// fois passée une seconde, au-delà de ce que le rythme d'un relais retient,
/// et reçu ce que le serveur lui avait envoyé avant un `ping`.
///
/// Toute autre notification est une erreur : aucune épreuve d'ici n'en
/// provoque, et une notification de ressource qui nommerait une autre
/// adresse ne serait pas celle qu'on compte.
async fn updates(session: &mut Session) -> Result<usize, Box<dyn StdError>> {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let pong = session.ask("ping", json!({})).await?;
    if pong["result"] != json!({}) {
        return Err(format!("ping sans réponse vide : {pong}").into());
    }
    let expected = json!({
        "jsonrpc": "2.0",
        "method": "notifications/resources/updated",
        "params": { "uri": URI },
    });
    if let Some(other) = session.notifications().iter().find(|got| **got != expected) {
        return Err(format!("notification inattendue : {other}").into());
    }
    Ok(session.notifications().len())
}

/// Attend que le registre de `server` tienne `count` abonnés, au plus
/// [`PATIENCE`] : un retrait se fait quand la session tombe, ou quand un
/// relais perd son envoi, hors de l'appel qui le provoque.
async fn settled(server: &SvarogServer, count: usize) -> TestResult {
    let waited = tokio::time::timeout(PATIENCE, async {
        while server.subscribed() != count {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await;
    if waited.is_err() {
        let held = server.subscribed();
        return Err(format!("{held} abonnés au lieu de {count} au bout de {PATIENCE:?}").into());
    }
    Ok(())
}
