//! Les transitions que les extensions actives offrent aux coupes
//! (SV-552), telles que l'onglet Transitions et la liste « Forme » de
//! l'inspecteur les rangent sous leur paquet : le nom et le titre de leur
//! extension, et leur définition jugée.

use svarog_render::TransitionDef;
use svarog_timeline::{EffectToken, ExtensionTransition};

use super::super::manifest::Manifest;
use super::Offers;

/// Une transition offerte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    /// Le nom de l'extension, celui que la coupe garde.
    pub extension: EffectToken,
    /// Le titre de l'extension, l'intertitre sous lequel elle se range.
    pub owner: String,
    /// Ce que la transition est.
    pub transition: TransitionDef,
}

impl Passage {
    /// La référence que le projet garde de cette transition.
    #[must_use]
    pub fn placed(&self) -> ExtensionTransition {
        ExtensionTransition {
            extension: self.extension.clone(),
            transition: self.transition.id.clone(),
        }
    }
}

/// Les transitions de `manifests`, dans l'ordre des extensions puis de
/// leurs manifestes.
pub(super) fn of<'a>(manifests: impl Iterator<Item = &'a Manifest>) -> Vec<Passage> {
    manifests
        .filter_map(|manifest| {
            let extension = EffectToken::new(&manifest.name).ok()?;
            Some(manifest.transitions.iter().map(move |transition| Passage {
                extension: extension.clone(),
                owner: manifest.title.clone(),
                transition: transition.clone(),
            }))
        })
        .flatten()
        .collect()
}

impl Offers {
    /// Toutes les transitions offertes.
    #[must_use]
    pub fn passages(&self) -> &[Passage] {
        &self.transitions
    }

    /// L'offre de la transition que `placed` nomme ; `None` si son
    /// extension manque ou ne l'apporte plus.
    #[must_use]
    pub fn passage(&self, placed: &ExtensionTransition) -> Option<&Passage> {
        self.transitions.iter().find(|offer| {
            offer.extension == placed.extension && offer.transition.id == placed.transition
        })
    }
}
