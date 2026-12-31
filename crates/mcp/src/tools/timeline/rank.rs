//! Le rang d'historique au résumé de `timeline_inspect` (SV-269) : ce
//! qu'il reste à défaire et à refaire, et le nom de l'opération qui
//! tomberait la première de chaque côté.
//!
//! **Lu, jamais recalculé.** Les quatre valeurs viennent de l'[`Editor`]
//! du projet ouvert, sous le verrou qui prête la timeline : la page et son
//! rang décrivent le même instant, et ce que `timeline_edit` rend sous
//! `history_position` est ce que la lecture suivante rend. Les noms sont
//! ceux que `timeline_undo` et `timeline_redo` écriraient dans `undone` et
//! `redone` (`history/kind.rs`), le mot même de l'`op` qui a écrit ;
//! `null` de chaque côté qui n'a rien, écrit et non omis.
//!
//! **Au résumé, sur chaque page** : un client qui ne veut que savoir où en
//! est l'historique lit `limit: 1`, et un client qui lit plusieurs pages
//! peut comparer le rang de chacune à celui de la première.
//!
//! **Le rang n'est pas une version.** Il reste en place quand une écriture
//! tombe au palier de la profondeur, et un retour suivi d'une écriture de
//! même nature rend le même rang et le même nom sur un autre état
//! (`svarog_timeline`, `editor/history/tests/rank.rs`). Il n'entre pas
//! dans l'empreinte du curseur, qui ne garde que l'ordre de la suite :
//! pourquoi, et ce que ce choix laisse passer, est écrit dans `cursor.rs`.

use serde_json::{Map, Value, json};
use svarog_timeline::{EditKind, Editor};

use super::history::kind;

/// Ce que l'historique dit de lui-même, sans être parcouru.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rank {
    /// Combien d'opérations restent à défaire.
    pub(super) position: usize,
    /// Combien d'opérations restent à refaire.
    pub(super) redo_position: usize,
    /// Celle que le prochain `timeline_undo` défera.
    pub(super) undo: Option<EditKind>,
    /// Celle que le prochain `timeline_redo` refera.
    pub(super) redo: Option<EditKind>,
}

impl Rank {
    /// Le rang tel que `editor` le tient.
    pub(super) fn of(editor: &Editor) -> Self {
        Self {
            position: editor.history_position(),
            redo_position: editor.redo_position(),
            undo: editor.next_undo(),
            redo: editor.next_redo(),
        }
    }

    /// Les quatre champs du résumé, dans `fields`.
    pub(super) fn write(&self, fields: &mut Map<String, Value>) {
        fields.insert("history_position".to_owned(), json!(self.position));
        fields.insert("redo_position".to_owned(), json!(self.redo_position));
        fields.insert("next_undo".to_owned(), json!(self.undo.map(kind::name)));
        fields.insert("next_redo".to_owned(), json!(self.redo.map(kind::name)));
    }
}
