//! La lecture du projet d'un seul tenant, sur le serveur partagé (SV-276) :
//! un seul `resources/read` de `svarog://project/current`, la ressource que
//! le serveur écrit sous une seule prise du verrou du projet (SV-156,
//! `crates/mcp/src/resources.rs`). Elle décrit donc un seul état, quoi que
//! l'agent écrive pendant ce temps : la lecture par pages, dont chacune
//! reprend le verrou, voyait une écriture de l'agent tomber entre deux
//! pages, et sous un agent qui écrit sans pause, aucune n'aboutissait
//! (Écarts de SV-240). Une seule requête, aussi : le verrou n'est pris
//! qu'une fois par lecture, au lieu d'une fois par page.
//!
//! **Un refus voyage en erreur JSON-RPC**, une lecture de ressource
//! n'ayant pas de résultat `is_error` : sans projet ouvert, le serveur rend
//! `-32002` et porte en `data` le refus `no_project` sous la forme des
//! outils, que la fenêtre montre mot pour mot, comme elle montrait celui de
//! la première page. Toute autre erreur du protocole est une réponse qui ne
//! se lit pas.
//!
//! **Rien n'est servi d'un cache.** Le client de rmcp garde la réponse
//! d'une lecture de ressource le temps que son `ttlMs` lui accorde, et la
//! ressert ensuite au lieu de redemander, même à une relecture ; sur une
//! erreur, il ressert même la dernière gardée (`service/client/cache.rs`,
//! rmcp 3.3.0). Le serveur n'écrit aucun `ttlMs`, et rien n'est gardé : la
//! scène relue est toujours celle que le serveur vient d'écrire.
//!
//! **L'abonnement précède la lecture qui le suit** ([`subscribe`]) : une
//! écriture de l'agent faite avant la lecture y est lue, et toute écriture
//! d'après lui est notifiée. Ce qui tombe entre les deux est vu deux fois,
//! jamais aucune.

use rmcp::model::{ReadResourceRequestParams, ResourceContents, SubscribeRequestParams};
use rmcp::service::{Peer, RoleClient, ServiceError};

use super::decode::{self, Failure};
use crate::domain::{Current, Delivery, Scene};

/// L'adresse de la ressource du projet ouvert.
pub(super) const PROJECT: &str = "svarog://project/current";

/// Abonne la session de la fenêtre à la ressource du projet : le serveur
/// lui notifiera chaque écriture d'une autre session (SV-276, ADR 0017).
///
/// Ce que le serveur en dit n'est pas lu. Un serveur qui ne sert pas
/// l'abonnement, d'avant SV-276, le refuse par `-32601`, et la fenêtre
/// relit alors sur « Relire », après un geste, et au repli ; un serveur
/// perdu le sera aussi à la lecture qui suit, qui le dira.
pub(super) async fn subscribe(peer: &Peer<RoleClient>) {
    let request = SubscribeRequestParams::new(PROJECT);
    // `resources/subscribe` est le seul abonnement que le serveur sert à
    // une session du protocole 2025-11-25, celui que ce client négocie ;
    // `subscriptions/listen` n'est servi qu'au 2026-07-28 (ADR 0017).
    #[expect(
        deprecated,
        reason = "rmcp déprécie l'abonnement hérité au profit de listen, que le serveur ne sert pas"
    )]
    let subscribed = peer.subscribe(request).await;
    // Rien à en faire : voir plus haut.
    let _ = subscribed;
}

/// Le projet que le processus tient, lu d'une seule requête ; `name` est
/// celui qu'une ouverture a rendu.
pub(super) async fn scene(peer: &Peer<RoleClient>, name: Option<String>) -> Delivery {
    match read(peer).await {
        Ok(scene) => Delivery::Read { name, scene },
        Err(failure) => failure.into(),
    }
}

/// La scène que la ressource donne, ou ce qui l'a empêchée.
async fn read(peer: &Peer<RoleClient>) -> Result<Scene, Failure> {
    let request = ReadResourceRequestParams::new(PROJECT);
    let result = peer.read_resource(request).await.map_err(refused)?;
    let [ResourceContents::TextResourceContents { text, .. }] = result.contents.as_slice() else {
        return Err(Failure::Unexpected);
    };
    let current: Current = serde_json::from_str(text).map_err(|_| Failure::Unexpected)?;
    Ok(current.into())
}

/// L'échec d'une lecture : le refus que l'erreur porte en `data`, s'il se
/// lit ; sinon une réponse qui ne se lit pas, ou un serveur perdu.
fn refused(error: ServiceError) -> Failure {
    match error {
        ServiceError::McpError(error) => error
            .data
            .and_then(decode::parse)
            .map_or(Failure::Unexpected, Failure::Refused),
        other => decode::failed(&other),
    }
}
