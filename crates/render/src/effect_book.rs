//! Les effets que les extensions actives apportent (SV-510), d'un nom du
//! projet — l'extension et l'identifiant de l'effet — vers sa définition.
//!
//! Un clip ne garde que la référence et ses valeurs (`svarog_timeline::
//! ExtensionEffect`) ; ce que l'effet fait est dans le manifeste de son
//! extension. Le serveur lit les manifestes des extensions actives au
//! démarrage et remplit ce livre ; le compilateur le lit comme il lit
//! l'index des polices (`fonts.rs`) : il ne cherche rien, et un effet que
//! le livre ignore — une extension absente ou désactivée — n'est pas
//! rendu, sans refus. Aucun code d'extension ne tourne : un effet est une
//! chaîne de filtres ffmpeg d'une liste blanche (`effect_book/filters.rs`),
//! dont les options sont des gabarits jugés (`effect_book/template.rs`)
//! que remplissent des valeurs typées (`effect_book/values.rs`).
//!
//! Le livre range aussi les transitions des extensions (SV-552,
//! `effect_book/passage.rs`) : une référence du projet vers la forme
//! d'`xfade` qui la rend, prise dans une liste fermée
//! (`effect_book/xfade.rs`).

use std::collections::BTreeMap;

use svarog_timeline::{EffectToken, ExtensionEffect};

mod definition;
mod file;
mod filters;
mod listed;
mod param;
mod passage;
mod template;
mod values;
mod xfade;

pub use self::definition::{DefinitionError, EffectDef, EffectKind};
pub use self::file::{FileChoice, FileError};
pub use self::param::{Choice, Param, ParamError, Shape};
pub use self::passage::{TransitionDef, TransitionError};
pub use self::template::TemplateError;
pub use self::values::ValueError;
pub(crate) use self::values::Written;

/// Le livre vide, celui d'un appelant sans extension.
static NONE: EffectBook = EffectBook::new();

/// Les effets connus, par extension puis par identifiant ; et les
/// transitions, de même.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectBook {
    effects: BTreeMap<(EffectToken, EffectToken), EffectDef>,
    transitions: BTreeMap<(EffectToken, EffectToken), TransitionDef>,
}

/// Pourquoi un effet posé est refusé à l'écriture.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EffectRefusal {
    /// Aucune extension active n'apporte cet effet.
    #[error("effet « {extension}/{effect} » : aucune extension active ne l'apporte")]
    Unknown {
        /// L'extension nommée.
        extension: String,
        /// L'effet nommé.
        effect: String,
    },
    /// Une valeur refusée.
    #[error("effet « {effect} » : {source}")]
    Value {
        /// L'effet.
        effect: String,
        /// Le refus de la valeur.
        source: ValueError,
    },
}

impl EffectBook {
    /// Un livre vide.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            effects: BTreeMap::new(),
            transitions: BTreeMap::new(),
        }
    }

    /// Le livre vide, prêté pour toute la durée du programme : ce que
    /// passe à [`Assets`](crate::Assets) un appelant sans extension.
    #[must_use]
    pub fn none() -> &'static Self {
        &NONE
    }

    /// Range les effets `effects` de l'extension `extension` ; un effet
    /// de même nom déjà rangé est remplacé.
    pub fn add(&mut self, extension: &EffectToken, effects: impl IntoIterator<Item = EffectDef>) {
        for effect in effects {
            self.effects
                .insert((extension.clone(), effect.id.clone()), effect);
        }
    }

    /// La définition de l'effet que `applied` nomme, si une extension
    /// active l'apporte.
    #[must_use]
    pub fn find(&self, applied: &ExtensionEffect) -> Option<&EffectDef> {
        let key = (applied.extension.clone(), applied.effect.clone());
        self.effects.get(&key)
    }

    /// Juge `applied` : l'effet est connu, ses valeurs vont à sa
    /// définition.
    ///
    /// # Errors
    ///
    /// [`EffectRefusal::Unknown`] si aucune extension active ne
    /// l'apporte ; [`EffectRefusal::Value`] pour une valeur refusée.
    pub fn judge(&self, applied: &ExtensionEffect) -> Result<(), EffectRefusal> {
        let definition = self.find(applied).ok_or_else(|| EffectRefusal::Unknown {
            extension: applied.extension.to_string(),
            effect: applied.effect.to_string(),
        })?;
        definition
            .judge(&applied.values)
            .map_err(|source| EffectRefusal::Value {
                effect: applied.effect.to_string(),
                source,
            })
    }
}

#[cfg(test)]
mod tests;
