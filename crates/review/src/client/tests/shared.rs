//! L'attache partagée (`client/shared.rs`), contre le bouchon qui y joue le
//! serveur de l'agent : un projet pour toutes les sessions, que la fenêtre
//! lit et écrit sans l'ouvrir ni le fermer (ADR 0016), et qu'elle lit
//! d'une seule requête, la ressource du projet (`client/current.rs`). La
//! lecture est dans `shared/reading.rs`, l'écriture dans
//! `shared/writing.rs`, ce que le serveur notifie et le repli dans
//! `shared/following.rs`.
//!
//! Chaque épreuve compare la suite exacte des requêtes que la fenêtre a
//! envoyées, si bien qu'aucun `project_close` ni `project_save` n'y passe
//! sans la faire tomber, sur aucun chemin : refus, réponse illisible et
//! sauvegarde automatique refusée compris ; ni aucune page de
//! `timeline_inspect` hors de la garde d'une écriture.

mod following;
mod reading;
mod writing;

use serde_json::{Value, json};

use super::bench::{at_current_rank, like_main, outcome};
use super::reading::no_project;
use super::stub::Reply;
use super::writing::after;
use crate::domain::Refusal;

/// Un processus qui ne tient aucun projet : la ressource et chaque page
/// sont refusées par `no_project`, et `project_open` aboutit.
fn unopened(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("resources/read", _) => unreadable(),
        (_, Some("timeline_inspect" | "media_list")) => outcome(&no_project(), true),
        _ => like_main(method, params),
    }
}

/// Un processus qui ne tient aucun projet tant qu'aucun `project_open`
/// n'est passé, puis le projet de test ; `open` répond à l'ouverture.
fn opened_by(open: Reply, method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("project_open") => open,
        _ if !after(seen, "project_open") => unopened(method, params),
        _ => like_main(method, params),
    }
}

/// La lecture de la ressource refusée faute de projet ouvert, telle que
/// `svarog-mcp` l'écrit : introuvable, le refus des outils en `data`.
fn unreadable() -> Reply {
    Reply::Rejected(json!({
        "code": -32002,
        "message": "aucun projet ouvert",
        "data": no_project(),
    }))
}

/// Plan3 en 151/24, le fondu de sa coupe d'entrée retiré, écrits dans la
/// ressource : l'état que `moved` (`client/tests/writing.rs`) écrit dans la
/// page.
fn moved_state(state: &mut Value) {
    let v1 = &mut state["timeline"]["tracks"][0];
    v1["clips"][2]["position"] = json!("151/24");
    if let Some(fades) = v1["transitions"].as_object_mut() {
        fades.remove("6/1");
    }
}

/// `no_project`, tel que la fenêtre doit le montrer.
fn no_project_refusal() -> Refusal {
    Refusal {
        code: "no_project".to_owned(),
        message: "aucun projet ouvert".to_owned(),
    }
}

/// `already_open`, tel que le serveur l'écrit au `project_open` d'un
/// processus qui tient déjà un projet.
fn already_open() -> Value {
    json!({
        "code": "already_open",
        "details": null,
        "message": "projet déjà ouvert dans ce service : C:\\montage\\test.svarog",
    })
}

/// La scène que `page` fait au rang de la ressource : ce que la relecture
/// du serveur partagé rend (`bench::at_current_rank`).
fn shared_scene(page: Value) -> Result<crate::domain::Scene, Box<dyn std::error::Error>> {
    super::writing::scene_of(at_current_rank(page)?)
}
