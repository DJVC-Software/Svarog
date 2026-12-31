//! La ressource du projet par le protocole, sur des sessions réelles : ce
//! que le serveur annonce et liste (`listing.rs`), ce qu'une lecture porte
//! et ce qu'elle refuse (`reading.rs`), une lecture sous huit sessions qui
//! écrivent (`sharing.rs`), et le banc de ce qu'elle coûte (`bench.rs`,
//! `#[ignore]`).
//!
//! **L'adresse est écrite ici en toutes lettres**, jamais importée : une
//! épreuve qui lirait la constante du code suivrait une adresse renommée
//! des deux côtés à la fois. Aucun média n'est importé ici : le catalogue
//! d'un projet qui en porte, qui demande ffmpeg, s'éprouve avec les outils
//! des médias (`tools/media/tests/catalog.rs`).

use std::error::Error as StdError;
use std::path::Path;

use serde_json::{Value, json};
use svarog_timeline::{Timecode, Timeline};

use crate::server::SvarogServer;
use crate::testing::{self, CUT, Session, TestResult, Workspace, with_a_bare_cut};

mod bench;
mod listing;
mod reading;
mod sharing;

/// L'adresse de la ressource du projet ouvert.
const URI: &str = "svarog://project/current";

/// Une session de `server` qui y a ouvert le projet écrit en `path`.
async fn opened(server: &SvarogServer, path: &Path) -> Result<Session, Box<dyn StdError>> {
    let mut session = Session::serve(server.clone());
    let params = json!({ "path": path.to_string_lossy() });
    let opened = session.call("project_open", params).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok(session)
}

/// L'état que la ressource porte, lu par `session`.
async fn current(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    let read = session.resource(URI).await?;
    state_of(&read)
}

/// L'objet JSON d'une lecture : son seul contenu, à l'adresse lue, en
/// texte `application/json`.
fn state_of(read: &Value) -> Result<Value, Box<dyn StdError>> {
    let contents = read["contents"].as_array().map(Vec::as_slice);
    let Some([content]) = contents else {
        return Err(format!("un seul contenu attendu : {read}").into());
    };
    if content["uri"] != URI || content["mimeType"] != "application/json" {
        return Err(format!("contenu d'une autre adresse ou d'un autre type : {read}").into());
    }
    let text = content["text"]
        .as_str()
        .ok_or_else(|| format!("contenu sans texte : {read}"))?;
    Ok(serde_json::from_str(text)?)
}

/// Les quatre champs du rang que `state` porte.
fn rank(state: &Value) -> Value {
    json!({
        "history_position": state["history_position"],
        "redo_position": state["redo_position"],
        "next_undo": state["next_undo"],
        "next_redo": state["next_redo"],
    })
}

/// Vrai si la coupe de [`with_a_bare_cut`] porte un fondu dans la timeline
/// de `state`, décodée par le domaine : ce qui ne se relit pas en
/// [`Timeline`] n'est pas la forme du fichier de projet.
fn faded(state: &Value) -> Result<bool, Box<dyn StdError>> {
    let timeline: Timeline = serde_json::from_value(state["timeline"].clone())?;
    let track = timeline.tracks().first().ok_or("timeline sans piste")?;
    Ok(track.transition_at(Timecode::new(2, 1)?).is_some())
}

/// Les paramètres de `timeline_edit` qui posent un fondu d'une
/// demi-seconde sur la coupe, sa piste lue par `session`.
async fn fade(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    let page = session.call("timeline_inspect", json!({})).await?;
    let track = page["structuredContent"]["tracks"][0]["track_id"].clone();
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

/// Une session qui a ouvert la coupe nue de [`with_a_bare_cut`], écrite
/// dans `workspace`, et le serveur qu'elle partage.
async fn on_a_cut(workspace: &Workspace) -> Result<(SvarogServer, Session), Box<dyn StdError>> {
    let path = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&path)?;
    let server = testing::server(workspace.path())?;
    let session = opened(&server, &path).await?;
    Ok((server, session))
}
