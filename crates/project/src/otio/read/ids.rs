//! Le générateur d'identifiants du montage relu : ce que le fichier porte, et
//! ce qu'il faut donner au reste.
//!
//! Le générateur ne traverse pas l'OTIO (SV-117, obstacle 1) : mesuré, un
//! montage dont `ids.next` vaut 11 et le même à 13 rendent le **même texte**,
//! au caractère près. Aucune lecture ne peut donc le restituer, et ce module ne
//! prétend pas le faire : il le **reprend au-delà de tout ce que le document
//! nomme**, la seule règle qui garantisse qu'un identifiant déjà porté ne soit
//! jamais resservi. Sur nos propres fichiers, les deux valeurs coïncident —
//! l'export écrit ce que le montage portait, et un montage qui n'a rien
//! supprimé a son prochain identifiant juste au-dessus du plus grand porté. Un
//! projet qui a supprimé des entités revient donc avec un générateur plus bas
//! que celui qu'il avait, et rien dans le texte ne permet de le savoir
//! (SV-333).
//!
//! **Les identifiants sont relevés sur le document entier, avant toute
//! lecture.** Un objet que le montage ne porte pas — un clip qu'aucun média ne
//! résout, une piste imbriquée, un marqueur posé sur un clip — a pu porter un
//! identifiant, et le resservir à un autre objet ferait de deux entités du
//! montage d'origine une seule. Le relevé est donc un parcours de la valeur
//! JSON, et non des objets retenus.
//!
//! **Les identifiants du domaine sont scellés** : leur entier ne circule pas
//! dans les signatures (`timeline/ids.rs`), et leur seule porte documentée est
//! leur forme écrite, cet entier. C'est par elle que ce module les lit — un
//! nombre sous `metadata.svarog` — et par elle qu'il les rend — la valeur
//! qu'une piste, un clip ou un marqueur portera dans la forme écrite du montage
//! (`stored.rs`). Rien ici ne construit d'identifiant typé, ce que le domaine
//! réserve à son générateur.
//!
//! Ce que le relevé nomme est **recopié** des trois blocs de `meta.rs` plutôt
//! que dérivé de leurs types : un bloc qui gagnerait un identifiant sans que
//! cette liste bouge ferait resservir cet identifiant, et le domaine refuse
//! alors le montage ([`Error::DuplicateClip`](svarog_timeline::Error)) au lieu
//! de le rendre faux.

use serde::Serialize;
use serde_json::Value;

use super::meta;
use crate::error::Error;

/// Le générateur du montage relu.
#[derive(Debug)]
pub(super) struct Ids {
    /// Le prochain identifiant, au-delà de tout ce que le document nomme.
    next: u64,
}

impl Ids {
    /// Le générateur qui reprend au-delà de chaque identifiant que `document`
    /// nomme.
    pub(super) fn of(document: &Value) -> Self {
        let mut next = 0;
        raise(document, &mut next);
        Self { next }
    }

    /// Un identifiant que le document ne portait pas.
    ///
    /// Au-delà du dernier identifiant possible, la valeur ne monte plus, comme
    /// le générateur du domaine s'y arrête
    /// ([`IdGen::skip_past`](svarog_timeline::IdGen)). Deux objets neufs la
    /// partageraient alors, et le montage est refusé pour identifiant porté deux
    /// fois. Un objet qui portait `u64::MAX` lui-même échappe à ce refus : le
    /// générateur plafonne à cette valeur au lieu de passer au-dessus, et
    /// `Timeline::validate` rapporte l'écart (`IdAboveGenerator`) sans que
    /// l'import le prononce — [`ImportReport`](super::ImportReport) ne porte pas
    /// de liste de violations, contrairement à `LoadReport`. Un document de
    /// `2^64` objets n'existe pas, et celui-là n'est pas rendu faux.
    pub(super) fn mint(&mut self) -> u64 {
        let minted = self.next;
        self.next = minted.saturating_add(1);
        minted
    }

    /// Le prochain identifiant, celui que la forme écrite du montage porte.
    pub(super) const fn next(&self) -> u64 {
        self.next
    }
}

/// L'identifiant écrit d'un objet relu : celui que le fichier portait, ou un
/// neuf.
///
/// # Errors
///
/// [`Error::Json`] si un identifiant du domaine ne s'écrit pas, ce qu'aucun
/// des sept ne fait.
pub(super) fn identifier(carried: Option<impl Serialize>, ids: &mut Ids) -> Result<Value, Error> {
    match carried {
        Some(id) => written(id),
        None => Ok(Value::from(ids.mint())),
    }
}

/// La forme écrite d'un identifiant du domaine : l'entier qu'il enveloppe.
///
/// # Errors
///
/// [`Error::Json`] si l'identifiant ne s'écrit pas.
pub(super) fn written(id: impl Serialize) -> Result<Value, Error> {
    serde_json::to_value(id).map_err(|source| Error::Json { source })
}

/// Relève `next` au-delà de chaque identifiant que les blocs `metadata.svarog`
/// de `value` nomment, elle et tout ce qu'elle contient.
fn raise(value: &Value, next: &mut u64) {
    match value {
        Value::Object(fields) => {
            raise_above(fields.get("metadata"), next);
            for child in fields.values() {
                raise(child, next);
            }
        }
        Value::Array(items) => {
            for item in items {
                raise(item, next);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => (),
    }
}

/// Relève `next` au-delà des identifiants que le bloc `svarog` de cette
/// métadonnée nomme, quand il y en a un.
fn raise_above(metadata: Option<&Value>, next: &mut u64) {
    let Some(svarog) = metadata.and_then(meta::svarog) else {
        return;
    };
    for carried in named(svarog) {
        *next = (*next).max(carried.saturating_add(1));
    }
}

/// Les identifiants qu'un bloc `metadata.svarog` nomme, sous l'une ou l'autre
/// de ses formes : `{id, media, speed}` pour un clip, `{text: {id, …}}` pour un
/// calque, `{id, …}` pour une piste et pour un marqueur.
///
/// Lus en entiers, sans typer le bloc : lequel des types le lit dépend de la
/// référence du clip (`meta.rs`), et le relevé n'a pas à le savoir — il a à ne
/// rien manquer. Ce qui n'est pas un entier ici n'est pas un identifiant, et la
/// lecture typée le refusera.
fn named(svarog: &Value) -> impl Iterator<Item = u64> {
    let layer = svarog.get("text").and_then(|text| number(text, "id"));
    [number(svarog, "id"), number(svarog, "media"), layer]
        .into_iter()
        .flatten()
}

/// Le champ `name` de `object`, s'il porte un entier positif.
fn number(object: &Value, name: &str) -> Option<u64> {
    object.get(name).and_then(Value::as_u64)
}

#[cfg(test)]
mod tests;
