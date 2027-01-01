//! Un geste fait dans un bloc ouvert (SV-526) : `timeline_edit` `batch
//! {block, ops}`, le lot qui écrit le contenu du bloc en un pas de
//! l'historique du projet.
//!
//! **Ce qui ne part pas par `timeline_edit` part tel quel** : l'historique
//! est commun au projet et à ses blocs, et Annuler défait le dernier pas,
//! où qu'il ait été fait.

use rmcp::model::CallToolRequestParams;
use serde_json::Value;

use super::other::other;
use super::{edit, fields, text};
use crate::domain::Op;

/// L'appel de `op` s'il ne part pas par le `timeline_edit` du projet : un
/// geste fait dans un bloc, ou ce qu'[`other`] nomme.
pub(super) fn routed(op: &Op) -> Option<CallToolRequestParams> {
    match op {
        Op::Inside(block, op) => Some(inside(block, op)),
        _ => other(op),
    }
}

/// L'appel de `op`, fait dans le bloc dont `block` est le média.
fn inside(block: &str, op: &Op) -> CallToolRequestParams {
    if other(op).is_some() {
        return edit(op);
    }
    let written = |op: &Op| Value::Object(edit(op).arguments.unwrap_or_default());
    let ops: Vec<Value> = match op {
        Op::Batch(ops) => ops.iter().map(written).collect(),
        single => vec![written(single)],
    };
    let arguments = fields([
        ("op", text("batch")),
        ("block", text(block)),
        ("ops", Value::Array(ops)),
    ]);
    CallToolRequestParams::new("timeline_edit").with_arguments(arguments)
}
