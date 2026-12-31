//! Ce qu'une opération rend : ce qu'elle a créé, la timeline après, et où
//! en est l'historique.

use serde_json::{Map, Value, json};
use svarog_timeline::{ClipId, Editor, MarkerId, Timecode, TrackId};

use crate::error::text;
use crate::tools::time;

/// Les entités qu'une opération a créées et qu'une autre peut nommer.
///
/// Trois listes, toujours présentes, vides quand l'opération n'a rien créé :
/// l'agent lit toujours la même forme, et n'a pas à savoir laquelle de
/// vingt-trois opérations rend quoi. Le groupe qu'un `link` crée n'y est
/// pas : aucune opération ne nomme un groupe (`link.rs`).
pub(super) struct Created {
    /// Clips créés : un par `insert` et par `overwrite`, deux par `split`,
    /// dans l'ordre où ils se suivent sur la piste ; deux par clip que
    /// `split_all` coupe, de même, piste par piste dans l'ordre des coupes.
    /// Les membres liés qu'une coupe emporte n'y sont pas, pour l'un comme
    /// pour l'autre.
    pub(super) clips: Vec<ClipId>,
    /// Pistes créées : une par `add_track`.
    pub(super) tracks: Vec<TrackId>,
    /// Marqueurs créés : un par `set_marker`, que `remove_marker` recopie.
    pub(super) markers: Vec<MarkerId>,
}

/// L'opération faite, et l'état qu'elle laisse.
pub(super) struct Done {
    /// Ce qu'elle a créé.
    pub(super) created: Created,
    /// Durée de la timeline après elle.
    pub(super) duration: Timecode,
    /// Combien d'opérations restent à défaire.
    pub(super) position: usize,
}

impl Created {
    /// Rien de créé : les opérations qui retirent, déplacent, rognent ou
    /// règlent.
    pub(super) const fn nothing() -> Self {
        Self {
            clips: Vec::new(),
            tracks: Vec::new(),
            markers: Vec::new(),
        }
    }

    /// Un clip créé.
    pub(super) fn clip(id: ClipId) -> Self {
        Self {
            clips: vec![id],
            ..Self::nothing()
        }
    }

    /// Les morceaux d'une ou plusieurs coupes, dans l'ordre de la piste.
    pub(super) fn pieces(clips: Vec<ClipId>) -> Self {
        Self {
            clips,
            ..Self::nothing()
        }
    }

    /// Une piste créée.
    pub(super) fn track(id: TrackId) -> Self {
        Self {
            tracks: vec![id],
            ..Self::nothing()
        }
    }

    /// Ce que `self` puis `next` ont créé, bout à bout : les créations
    /// des opérations d'un lot, dans leur ordre.
    ///
    /// Un clip n'y est qu'une fois de suite (SV-474) : un `split` qui
    /// suit la pose de son clip le rend en premier morceau, et l'agent qui
    /// compte les rangs y lirait deux clips. Posé puis coupé, un plan
    /// unique devient ainsi ses morceaux, à la place du clip posé.
    pub(super) fn followed_by(mut self, next: Self) -> Self {
        let mut clips = next.clips.into_iter().peekable();
        if clips.peek().is_some() && clips.peek() == self.clips.last() {
            clips.next();
        }
        self.clips.extend(clips);
        self.tracks.extend(next.tracks);
        self.markers.extend(next.markers);
        self
    }

    /// Un marqueur créé.
    pub(super) fn marker(id: MarkerId) -> Self {
        Self {
            markers: vec![id],
            ..Self::nothing()
        }
    }
}

impl Done {
    /// L'état lu sur `editor` après `created`.
    pub(super) fn new(created: Created, editor: &Editor) -> Self {
        Self {
            created,
            duration: editor.timeline().duration(),
            position: editor.history_position(),
        }
    }
}

/// La réponse de l'outil : ce qui a été créé, la durée après, et le rang de
/// l'historique.
///
/// Le rang dit à l'agent où il en est d'un enchaînement : il l'a vu
/// augmenter d'une opération à l'autre, et le voir stagner lui apprend
/// qu'une opération n'a rien écrit — un écart nul, un retrait de ce qui
/// n'était pas là, un réglage déjà en place.
pub(super) fn report(done: &Done) -> Value {
    let mut fields = Map::new();
    fields.insert(
        "created_clip_ids".to_owned(),
        json!(ids(&done.created.clips)),
    );
    fields.insert(
        "created_marker_ids".to_owned(),
        json!(ids(&done.created.markers)),
    );
    fields.insert(
        "created_track_ids".to_owned(),
        json!(ids(&done.created.tracks)),
    );
    time::write(&mut fields, "duration", done.duration);
    fields.insert("history_position".to_owned(), json!(done.position));
    Value::Object(fields)
}

/// Les identifiants en chaînes décimales, dans l'ordre reçu (ADR 0007).
fn ids<T: Copy + serde::Serialize>(entities: &[T]) -> Vec<Value> {
    entities.iter().map(|id| text(*id)).collect()
}
