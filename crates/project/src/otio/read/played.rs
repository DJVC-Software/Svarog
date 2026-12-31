//! Laquelle de ses références un clip joue : les deux formes que les fichiers
//! portent.
//!
//! Mesuré (SV-117, obstacle 4) : notre export écrit un `Clip.1` avec un seul
//! champ `media_reference`, et `opentimelineio` 0.18.1 réécrit le même clip en
//! `Clip.2` avec une **carte** `media_references` plus une
//! `active_media_reference_key` — `"DEFAULT_MEDIA"` dans tous les clips
//! produits. Les deux formes se lisent, sans quoi l'import ne relit pas un
//! fichier passé par la bibliothèque de référence, c'est-à-dire par
//! `otiotool`, que nos propres épreuves d'intégration appellent déjà.
//!
//! Trois décisions, dites ici parce qu'un fichier peut les mettre en défaut :
//!
//! - la carte, dès qu'elle porte une entrée, **gouverne** ; le champ seul est
//!   la forme de repli. Seul un logiciel qui écrit la carte peut écrire les
//!   deux, et la carte est alors sa vérité ;
//! - sans `active_media_reference_key`, la clé est celle qu'OTIO écrit par
//!   défaut. Ce n'est pas un choix de ce module : c'est la constante du
//!   format, et prendre « la première entrée » désignerait un média que
//!   personne n'a désigné ;
//! - les entrées que la clé active ne nomme pas — un proxy, une autre
//!   qualité — ne sont pas portées par le montage : elles partent dans
//!   `dropped`, nommées par leur clé et leur schéma.
//!
//! Un clip qui ne porte aucune des deux formes n'est pas un refus : il ne
//! nomme aucun média, et c'est tout ce que la lecture peut en dire.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::dropped::Dropped;
use super::reference::{Reference, Source};
use crate::error::Error;

/// La clé de la référence active quand le clip ne la nomme pas, telle
/// qu'`opentimelineio` 0.18.1 l'écrit dans chaque carte qu'il produit.
const DEFAULT_KEY: &str = "DEFAULT_MEDIA";

/// Les champs d'un clip qui disent ce qu'il joue, sous les deux formes.
#[derive(Debug, Deserialize)]
pub(super) struct Played {
    /// `Clip.1` : la référence, seule.
    media_reference: Option<Reference>,
    /// `Clip.2` : les références par clé.
    #[serde(default)]
    media_references: BTreeMap<String, Reference>,
    /// `Clip.2` : celle des clés que le clip joue.
    active_media_reference_key: Option<String>,
}

impl Played {
    /// Ce que le clip lu à `at` joue.
    ///
    /// # Errors
    ///
    /// [`Error::OtioField`] si `active_media_reference_key` nomme une clé
    /// qu'aucune entrée ne porte ; celles de [`Reference::source`] pour la
    /// référence retenue.
    ///
    /// [`Error::OtioField`]: crate::error::Error::OtioField
    pub(super) fn source(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Source<'_>, Error> {
        if self.media_references.is_empty() {
            return match &self.media_reference {
                Some(reference) => reference.source(&format!("{at}.media_reference"), dropped),
                None => Ok(Source::Nothing),
            };
        }
        let key = self
            .active_media_reference_key
            .as_deref()
            .unwrap_or(DEFAULT_KEY);
        let active = self.media_references.get(key).ok_or_else(|| {
            let detail =
                format!("« active_media_reference_key » nomme « {key} », absente de la carte");
            super::field_refusal(at, &detail)
        })?;
        for (name, left) in &self.media_references {
            if name != key {
                let at = format!("{at}.media_references[{name}]");
                dropped.push(Dropped::reference(&at, left.schema()));
            }
        }
        active.source(&format!("{at}.media_references[{key}]"), dropped)
    }
}

#[cfg(test)]
mod tests;
