//! Ce qu'une opération rend : le calque créé, la timeline après, et où en
//! est l'historique.
//!
//! La forme de `timeline_edit` (`timeline/edit/report.rs`), à la liste
//! d'identifiants près : l'agent qui a lu une réponse de l'un lit celle de
//! l'autre. Sa fonction n'est pas reprise telle quelle : elle écrit les
//! trois listes de `timeline_edit`, clips, marqueurs et pistes, qu'aucune
//! opération de calque ne remplit, et les rendre toujours vides ici coûterait des
//! tokens à chaque appel pour ne rien dire.

use serde_json::{Map, Value, json};
use svarog_timeline::{Editor, LayerId, Timecode};

use crate::error::text;
use crate::tools::time;

/// L'opération faite, et l'état qu'elle laisse.
pub(super) struct Done {
    /// Les calques créés, dans l'ordre ; aucun hors `create`.
    created: Vec<LayerId>,
    /// Durée de la timeline après elle.
    duration: Timecode,
    /// Combien d'opérations restent à défaire.
    position: usize,
}

impl Done {
    /// L'état lu sur `editor` après l'opération.
    pub(super) fn new(created: Vec<LayerId>, editor: &Editor) -> Self {
        Self {
            created,
            duration: editor.timeline().duration(),
            position: editor.history_position(),
        }
    }
}

/// La réponse de l'outil : les calques créés, la durée après, et le rang de
/// l'historique.
///
/// `created_layer_ids` est toujours présente, vide hors `create` : la même
/// forme pour les trois opérations. Le rang qui ne bouge pas dit à l'agent
/// qu'un `update` n'a rien écrit, les valeurs demandées étant déjà celles
/// du calque.
pub(super) fn report(done: &Done) -> Value {
    let mut fields = Map::new();
    let created: Vec<Value> = done.created.iter().map(|id| text(*id)).collect();
    fields.insert("created_layer_ids".to_owned(), json!(created));
    time::write(&mut fields, "duration", done.duration);
    fields.insert("history_position".to_owned(), json!(done.position));
    Value::Object(fields)
}
