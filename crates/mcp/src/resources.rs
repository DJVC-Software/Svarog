//! Les ressources du serveur (SV-156) : une seule,
//! `svarog://project/current`, l'état du projet ouvert lu d'un tenant.
//!
//! **Une lecture, un état.** Le rang d'historique, la timeline et le
//! catalogue des médias s'écrivent sous une seule prise du verrou du
//! projet : quelles que soient les sessions qui écrivent (ADR 0016), une
//! lecture décrit un seul instant. La lecture par pages de
//! `timeline_inspect` ne le peut pas : chaque page reprend le verrou, une
//! écriture tombée entre deux pages périme le curseur, et sous un agent qui
//! écrit sans pause la fenêtre de montage n'assemblait aucune lecture
//! (Écarts de SV-240).
//!
//! **Ce qu'elle porte**, en un seul objet `application/json` :
//! - les quatre champs du rang de `timeline_inspect` — `history_position`,
//!   `redo_position`, `next_undo`, `next_redo` —, écrits par la même
//!   fonction ;
//! - `timeline`, dans la forme du fichier de projet (ADR 0005), celle que
//!   `svarog_timeline::Timeline` relit : un client qui la décode tient le
//!   domaine lui-même, invariants vérifiés, et non une vue à réassembler ;
//! - `media`, toutes les lignes de `media_list`, sans page : d'un média, le
//!   nom de son fichier, jamais son chemin (`tools/media/report.rs`).
//!
//! **Ni page ni plafond.** Les 64 Kio de l'ADR 0007 bornent une réponse
//! d'outil, que l'agent relit dans sa boucle ; une ressource se consulte
//! (ADR 0007, « La soupape »), et la découper en pages rouvrirait la course
//! que ce module ferme. Le prix est le temps du verrou, qui croît avec la
//! timeline : le banc de `tests/bench.rs` le mesure.
//!
//! **Toujours listée**, projet ouvert ou non : la liste ne change jamais,
//! et le serveur n'annonce donc pas `listChanged`. Sans projet ouvert,
//! c'est la lecture qui refuse.
//!
//! **Les refus sont des erreurs JSON-RPC** : une lecture de ressource n'a
//! pas de résultat `is_error`. Une adresse inconnue et l'absence de projet
//! ouvert rendent `-32002`, le code que la spécification donne à une
//! ressource introuvable — `rmcp` le change en `-32602` pour un client
//! 2026-07-28 (SEP-2164). L'adresse inconnue n'est pas recopiée : `rmcp`
//! journalise chaque erreur qu'il rend, et le journal ne recopie pas ce
//! que le client a écrit. L'absence de projet porte en `data` le refus
//! `no_project` sous la forme à trois champs des outils (ADR 0007), pour
//! qu'un client le montre comme il montre le leur. Un verrou empoisonné
//! rend `-32603`, comme à un outil (SV-219).
//!
//! **Elle s'écoute** (SV-276) : `resources/subscribe` inscrit le pair de la
//! session, qui reçoit `notifications/resources/updated` à chaque appel
//! d'une autre session qui a changé ce que le service sert (`notify.rs`),
//! au plus une fois par quart de seconde. Un refus qui a tiré un
//! identifiant n'est pas dit : la révision ne bouge pas, et seul le
//! générateur d'identifiants que la timeline porte (`ids`) a changé (ADR
//! 0017, « Ce qui notifie »).
//! S'abonner ne demande aucun projet ouvert : l'ouverture en est un
//! changement. Une adresse inconnue est refusée comme à la lecture ;
//! `resources/unsubscribe` d'une session qui n'écoutait pas aboutit.

use rmcp::model::{ErrorData, ListResourcesResult, ReadResourceResult, Resource, ResourceContents};
use rmcp::{Peer, RoleServer};
use serde::Serialize;
use serde_json::{Map, Value, json};
use svarog_timeline::Timeline;

use crate::error::{ToolError, ToolFailure};
use crate::notify::Slot;
use crate::server::SvarogServer;
use crate::tools;

#[cfg(test)]
mod tests;

/// L'adresse de la ressource du projet ouvert, que les notifications
/// nomment aussi.
pub(crate) const PROJECT_URI: &str = "svarog://project/current";

/// Le nom programmatique que `resources/list` lui donne.
const PROJECT_NAME: &str = "project";

/// Ce que la ressource contient : un objet JSON, écrit en texte.
const JSON: &str = "application/json";

// En français, comme les descriptions des outils : l'agent lit un seul
// catalogue, pas deux langues.
const PROJECT_DESCRIPTION: &str = "Le projet ouvert, lu d'un seul tenant : rang d'historique \
    comme timeline_inspect le rend, timeline dans la forme du fichier de projet, médias comme \
    media_list les rend. Refusée si aucun projet n'est ouvert.";

/// L'état écrit, qui emprunte le projet le temps de l'écrire.
#[derive(Serialize)]
struct Current<'a> {
    /// Les quatre champs du rang, à plat comme au résumé de
    /// `timeline_inspect`.
    #[serde(flatten)]
    rank: Map<String, Value>,
    /// La timeline, dans la forme du fichier de projet.
    timeline: &'a Timeline,
    /// Une ligne de `media_list` par média de l'index.
    media: Vec<Value>,
}

/// Les ressources du serveur : celle du projet ouvert, et elle seule.
pub(crate) fn listed() -> ListResourcesResult {
    let project = Resource::new(PROJECT_URI, PROJECT_NAME)
        .with_description(PROJECT_DESCRIPTION)
        .with_mime_type(JSON);
    ListResourcesResult::with_all_items(vec![project])
}

/// La ressource `uri`, lue d'un tenant.
///
/// # Errors
///
/// `-32002` pour une adresse que le serveur ne sert pas, et sans projet
/// ouvert ; `-32603` si le verrou du projet est empoisonné, ou si l'état ne
/// s'écrit pas.
pub(crate) fn read(server: &SvarogServer, uri: &str) -> Result<ReadResourceResult, ErrorData> {
    known(uri)?;
    let contents = ResourceContents::text(current(server)?, PROJECT_URI).with_mime_type(JSON);
    Ok(ReadResourceResult::new(vec![contents]))
}

/// Abonne la session de `slot` à `uri`, par `peer`, le pair de la session.
///
/// # Errors
///
/// `-32002` pour une adresse que le serveur ne sert pas.
pub(crate) fn subscribe(slot: &Slot, uri: &str, peer: Peer<RoleServer>) -> Result<(), ErrorData> {
    known(uri)?;
    slot.listen(peer);
    Ok(())
}

/// Désabonne la session de `slot` de `uri`.
///
/// # Errors
///
/// `-32002` pour une adresse que le serveur ne sert pas.
pub(crate) fn unsubscribe(slot: &Slot, uri: &str) -> Result<(), ErrorData> {
    known(uri)?;
    slot.forget();
    Ok(())
}

/// Refuse une adresse que le serveur ne sert pas, sans la recopier (en-tête
/// du module).
fn known(uri: &str) -> Result<(), ErrorData> {
    if uri == PROJECT_URI {
        Ok(())
    } else {
        Err(ErrorData::resource_not_found("ressource inconnue", None))
    }
}

/// L'état du projet ouvert, écrit en entier sous une seule prise du
/// verrou : la garde ne meurt qu'à la fin de cette fonction, une fois le
/// texte écrit. Prendre le rang sous une prise et la timeline sous une
/// autre laisserait une écriture tomber entre les deux.
fn current(server: &SvarogServer) -> Result<String, ErrorData> {
    let service = server.project().map_err(failed)?;
    let editor = service
        .editor()
        .map_err(|error| refused(&ToolError::from(error)))?;
    let state = Current {
        rank: tools::rank(editor),
        timeline: editor.timeline(),
        media: tools::catalog(server, &service),
    };
    serde_json::to_string(&state).map_err(|error| {
        // L'éditeur tient une timeline qui satisfait ses invariants, et le
        // fichier de projet l'écrit par la même forme : un échec ici n'est
        // pas une lecture à corriger, mais le serveur à réparer.
        let _ = error;
        ErrorData::internal_error("l'état du projet ne s'écrit pas", None)
    })
}

/// L'erreur JSON-RPC d'une prise du verrou qui n'a pas abouti.
fn failed(failure: ToolFailure) -> ErrorData {
    match failure {
        ToolFailure::Refused(refusal) => refused(&refusal),
        ToolFailure::Broken(error) => error,
    }
}

/// Le refus d'un service qui ne sert aucun projet : introuvable, et le
/// refus des outils en `data`.
fn refused(refusal: &ToolError) -> ErrorData {
    ErrorData::resource_not_found(refusal.message.clone(), Some(json!(refusal)))
}
