//! Ce qu'un parcours d'historique rend : les opérations parcourues, les
//! deux rangs, et la durée après.
//!
//! Les deux rangs, là où `timeline_edit` n'en rend qu'un : après un défait,
//! l'agent est à un état qu'il n'a pas écrit, et la réponse d'une écriture
//! ne peut jamais renseigner le côté « à refaire », qu'une écriture vide.
//! `timeline_inspect` les relit au résumé (SV-269) ; les rendre ici
//! épargne cet appel. La durée suit la
//! même forme que `timeline_edit`, au titre du résumé que l'ADR 0007
//! (« Idempotence ») exige de chaque écriture.
//!
//! **La liste porte le nom du sens parcouru**, `undone` ou `redone`, et
//! celle de l'autre sens est absente, non vide. C'est l'inverse de la règle
//! que `edit/report.rs` tient pour ses trois listes d'identifiants, et la
//! raison de cette règle ne vaut pas ici : là-bas l'agent ne peut pas
//! prévoir laquelle des vingt-trois opérations crée un clip, une piste ou un
//! marqueur, et une forme unique lui évite d'avoir à le savoir ; ici c'est
//! lui qui a choisi l'outil, donc le sens, et il n'a rien à prévoir. Le nom
//! du champ rend en échange la réponse lisible seule — dans un journal, une
//! transcription — sans l'appel qui l'a produite.

use serde_json::{Map, Value, json};
use svarog_timeline::{Editor, Timecode};

use crate::tools::time;

/// L'état où le parcours laisse le montage.
pub(super) struct State {
    /// Durée de la timeline après le parcours.
    duration: Timecode,
    /// Combien d'opérations restent à défaire.
    position: usize,
    /// Combien d'opérations restent à refaire.
    redo_position: usize,
}

impl State {
    /// L'état lu sur `editor`, le parcours fait.
    pub(super) fn new(editor: &Editor) -> Self {
        Self {
            duration: editor.timeline().duration(),
            position: editor.history_position(),
            redo_position: editor.redo_position(),
        }
    }
}

/// La réponse de l'outil : `names` sous `field` — `undone` ou `redone` —,
/// dans l'ordre où le parcours les a rencontrées, puis l'état qu'il laisse.
pub(super) fn report(state: &State, names: &[&'static str], field: &'static str) -> Value {
    let mut fields = Map::new();
    fields.insert(field.to_owned(), json!(names));
    time::write(&mut fields, "duration", state.duration);
    fields.insert("history_position".to_owned(), json!(state.position));
    fields.insert("redo_position".to_owned(), json!(state.redo_position));
    Value::Object(fields)
}
