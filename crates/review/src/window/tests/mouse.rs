//! La souris menée sur la fenêtre, et ce que le bouchon en a reçu.
//!
//! Le projet est celui de la vidéo de test (`bench::TEST_100`), à 24 i/s
//! et 40 pixels par seconde, la tête de lecture en zéro : sur V1, la piste
//! 4, plan1 (clip 6) sur [0, 120) pixels depuis le bord gauche du temps,
//! plan2 (clip 7) sur [120, 240), plan3 (clip 8) sur [240, 360), des
//! fondus en 3 s et 6 s ; sur Voix, la piste 5, la voix (clip 9) sur
//! [40, 440). Chaque attendu est écrit à la main depuis ces nombres.

use std::time::Duration;

use egui::{Pos2, Rect, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::Shown;
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::edited;

/// Le repère de la règle posé sur l'instant zéro.
const ZERO: &str = "00:00:00.000";

/// Le rectangle du nœud `label`.
pub(super) fn rect(shown: &Shown, label: &str) -> Result<Rect, String> {
    let node = shown.harness.query_by_label(label);
    Ok(node.ok_or_else(|| format!("« {label} » absent"))?.rect())
}

/// Le bord gauche du temps : l'abscisse du repère de l'instant zéro.
pub(super) fn origin(shown: &Shown) -> Result<f32, String> {
    Ok(rect(shown, ZERO)?.left())
}

/// L'étendue horizontale du nœud `label` depuis le bord gauche du temps.
pub(super) fn span(shown: &Shown, label: &str) -> Result<(f32, f32), String> {
    let (origin, rect) = (origin(shown)?, rect(shown, label)?);
    Ok((rect.left() - origin, rect.right() - origin))
}

/// Le point `x` pixels après le bord gauche du temps, au milieu de la
/// rangée de la piste `lane`.
pub(super) fn on(shown: &Shown, lane: &str, x: f32) -> Result<Pos2, String> {
    let row = rect(shown, lane)?;
    Ok(Pos2::new(origin(shown)? + x, row.center().y))
}

/// Un appui en `from`, puis le pointeur mené à chacun des écarts de `path`
/// depuis lui, une image chacun, sans relâcher ; puis une image de plus,
/// le pointeur immobile : un geste qu'egui décide sur une image ne se
/// dessine qu'à la suivante.
pub(super) fn press(shown: &mut Shown, from: Pos2, path: &[f32]) {
    shown.harness.hover_at(from);
    shown.harness.drag_at(from);
    for dx in path {
        shown.harness.hover_at(from + vec2(*dx, 0.0));
    }
    shown.harness.step();
    shown.harness.step();
}

/// Le relâchement en `at`, puis le pointeur parti.
pub(super) fn release(shown: &mut Shown, at: Pos2) {
    shown.harness.drop_at(at);
    shown.harness.step();
}

/// Les arguments de chaque `timeline_edit` que le bouchon a reçu.
pub(super) fn edits(shown: &Shown) -> Vec<Value> {
    let record = shown.stub.record();
    let edit = |(_, params): &&(String, Value)| params["name"] == "timeline_edit";
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record.requests.iter().filter(edit).map(arguments).collect()
}

/// Les requêtes que le bouchon a reçues.
pub(super) fn asked(shown: &Shown) -> usize {
    shown.stub.record().requests.len()
}

/// Vrai si aucune réponse n'arrive en 200 ms : un appel parti l'aurait
/// eue dans les 20 ms que le bouchon la retient.
pub(super) fn quiet(shown: &Shown) -> bool {
    while shown.rings.try_recv().is_ok() {}
    shown
        .rings
        .recv_timeout(Duration::from_millis(200))
        .is_err()
}

/// Une image après chaque réveil, jusqu'à ce qu'aucun n'arrive plus en
/// 200 ms : ce que la fenêtre a demandé jusque-là est répondu, et
/// [`quiet`] ne lit ensuite que ce qu'un geste aura envoyé.
///
/// Sans cela, une réponse lente à une demande d'avant le geste sonne
/// après lui, et passe pour un envoi. C'est la lecture retenue de
/// l'échec du runner macOS (SV-517) : un réveil y a été vu, sans que
/// l'épreuve dise ce qui l'avait causé.
pub(super) fn idle(shown: &mut Shown) -> Result<(), String> {
    for _ in 0..50 {
        shown.harness.step();
        if quiet(shown) {
            return Ok(());
        }
    }
    Err("la fenêtre ne se repose jamais".to_owned())
}

/// Ce que `svarog-mcp` rend sur `main`, `timeline_edit` et `project_save`
/// aboutis : la relecture rend le projet inchangé.
pub(super) fn accepts(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_edit") => edited(1),
        Some("project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}
