//! La pile des pistes : `Stack.1`, ce qu'une timeline empile.
//!
//! Les pistes y sont **parallèles**, non en suite : perdre un enfant n'en
//! déplace aucun autre. Un objet qui n'est pas une piste — un clip posé à même
//! la pile, ce qu'OTIO admet et que le montage ne porte pas — est donc nommé
//! dans `dropped` et laissé, sans refus ; c'est l'inverse de la règle d'une
//! piste, où ce qui n'est pas porté tient la place qu'il déclare (`child.rs`).
//! Les pistes sortent dans l'ordre d'empilement du fichier : la première au
//! fond, comme OTIO compose et comme l'export écrit.
//!
//! Les marqueurs de la pile sont ceux du montage — l'export les y met, la
//! timeline les porte, `otiotool` les y dit « global » —, et [`Stack::markers`]
//! les rend, `marker.rs` les lisant. Ils sont parallèles eux aussi : ce qui n'en
//! est pas un y est nommé et laissé.
//!
//! `source_range` rogne le montage entier, `effects` l'étire, `enabled` le
//! coupe : le montage ne porte aucun des trois — il n'est muet que par piste —,
//! et ils sont nommés quand ils portent quelque chose. La métadonnée de la pile
//! et sa teinte de même : celle de la timeline est à la racine (`root.rs`).

use serde::Deserialize;
use serde_json::Value;

use super::dropped::{self, Dropped};
use super::marker::{self, Marked};
use super::schema::Schema;
use super::track::{self, Laid, Track};
use crate::error::Error;

/// Le seul nom qu'une pile porte.
const NAME: &str = "Stack";

/// La plus haute version d'une pile que cette lecture lit.
const READ_VERSION: u32 = 1;

/// La pile des pistes, et l'objet dont elle vient.
#[derive(Debug)]
pub(super) struct Stack<'a> {
    /// L'objet lu : ses enfants s'y lisent sans les recopier.
    object: &'a Value,
    /// Les champs de la pile, ses enfants exceptés.
    fields: Fields,
}

/// Les champs d'un `Stack.1` dont la lecture dépend.
#[derive(Debug, Deserialize)]
struct Fields {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    /// Rogne le montage entier.
    #[serde(default)]
    source_range: Value,
    /// Étire le montage entier.
    #[serde(default)]
    effects: Value,
    /// La métadonnée de la pile : celle de la timeline est à la racine
    /// (`root.rs`), et le montage ne porte rien ici. L'export y écrit un objet
    /// vide, qui n'est pas une perte (`dropped.rs`).
    #[serde(default)]
    metadata: Value,
    /// La teinte de la pile dans l'interface de qui l'a écrite.
    #[serde(default)]
    color: Value,
    /// Coupe le montage **entier** : le montage n'est muet que par piste, et une
    /// pile désactivée revenait active sans un mot. Absent, la pile joue.
    enabled: Option<bool>,
}

impl<'a> Stack<'a> {
    /// La pile que `object` porte, lue à `at`.
    ///
    /// # Errors
    ///
    /// [`Error::OtioField`] si un champ n'a pas le type attendu, si
    /// l'`OTIO_SCHEMA` n'est pas `Nom.version`, ou si l'objet n'est pas une
    /// pile ; [`Error::OtioSchemaTooNew`] si la pile se dit d'une version plus
    /// récente que celle qui est lue.
    pub(super) fn read(object: &'a Value, at: &str) -> Result<Self, Error> {
        let fields = Fields::deserialize(object).map_err(|source| Error::OtioField {
            at: at.to_owned(),
            source,
        })?;
        let schema = Schema::read(&fields.schema, at)?;
        if schema.name != NAME {
            let detail = format!("« {} » n'est pas une pile de pistes", fields.schema);
            return Err(super::field_refusal(at, &detail));
        }
        schema.at_most(READ_VERSION, at)?;
        Ok(Self { object, fields })
    }

    /// Les pistes de la pile, dans l'ordre d'empilement, chacune remise en
    /// place ; ce qui n'est pas une piste est nommé et laissé.
    ///
    /// # Errors
    ///
    /// Celles de [`Track::read`] et de [`Track::lay`] pour chaque piste ;
    /// [`Error::OtioField`] si `children` n'est pas une liste ou si un enfant
    /// ne déclare pas son schéma.
    pub(super) fn tracks(
        &self,
        at: &str,
        dropped: &mut Vec<Dropped>,
    ) -> Result<Vec<Laid<'a>>, Error> {
        dropped::note_if_set(at, "source_range", &self.fields.source_range, dropped);
        dropped::note_if_set(at, "effects", &self.fields.effects, dropped);
        dropped::note_if_set(at, "metadata", &self.fields.metadata, dropped);
        dropped::note_if_set(at, "color", &self.fields.color, dropped);
        // Seul `false` est une perte : une pile active est ce que le montage
        // porte de toute façon.
        if self.fields.enabled == Some(false) {
            dropped.push(Dropped::field(at, "enabled"));
        }
        let mut laid = Vec::new();
        for (index, object) in super::children(self.object, at)?.iter().enumerate() {
            let at = format!("{at}.children[{index}]");
            let declared = declared(object, &at)?;
            if !track::NAMES.contains(&Schema::read(declared, &at)?.name) {
                dropped.push(Dropped::item(&at, declared));
                continue;
            }
            laid.push(Track::read(object, &at)?.lay(&at, dropped)?);
        }
        Ok(laid)
    }

    /// Les marqueurs du montage : ceux que la pile porte, l'export les y
    /// mettant, et qui appartiennent à la timeline plutôt qu'à un item.
    ///
    /// # Errors
    ///
    /// Celles de [`marker::markers`].
    pub(super) fn markers(
        &self,
        at: &str,
        dropped: &mut Vec<Dropped>,
    ) -> Result<Vec<Marked>, Error> {
        marker::markers(self.object, at, dropped)
    }
}

/// L'`OTIO_SCHEMA` que l'enfant lu à `at` déclare.
///
/// Lu avant de descendre dans l'objet : c'est lui qui dit si l'enfant est une
/// piste, et le nommer dans `dropped` quand il n'en est pas une demande de
/// l'avoir sous la main.
fn declared<'a>(object: &'a Value, at: &str) -> Result<&'a str, Error> {
    object
        .get("OTIO_SCHEMA")
        .and_then(Value::as_str)
        .ok_or_else(|| super::field_refusal(at, "champ « OTIO_SCHEMA » manquant"))
}

#[cfg(test)]
mod tests;
