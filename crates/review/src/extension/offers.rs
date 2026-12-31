//! Les effets que les extensions actives offrent aux clips (SV-510), tels
//! que la carte « Effets d'extension » de l'inspecteur les propose : le nom
//! et le titre de leur extension, et leur définition jugée.
//!
//! Le serveur tient le même livre de son côté (`cmd/svarog-mcp/src/
//! effects.rs`), lu des mêmes dossiers ; c'est lui qui juge et qui rend.
//! La fenêtre ne s'en sert que pour dessiner les réglages et dire un
//! effet manquant.

use svarog_render::EffectDef;
use svarog_timeline::{EffectToken, ExtensionEffect};

use super::catalog::Found;

/// Un effet offert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Le nom de l'extension, celui que le clip garde.
    pub extension: EffectToken,
    /// Le titre de l'extension, montré à côté de celui de l'effet.
    pub owner: String,
    /// Ce que l'effet est.
    pub effect: EffectDef,
}

/// Les effets offerts, dans l'ordre des extensions puis de leurs
/// manifestes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offers(Vec<Offer>);

impl Offers {
    /// Les effets des extensions valides de `actives`.
    #[must_use]
    pub fn of(actives: &[Found]) -> Self {
        let offers = actives
            .iter()
            .filter_map(|found| found.manifest.as_ref().ok())
            .filter_map(|manifest| {
                let extension = EffectToken::new(&manifest.name).ok()?;
                Some(manifest.effects.iter().map(move |effect| Offer {
                    extension: extension.clone(),
                    owner: manifest.title.clone(),
                    effect: effect.clone(),
                }))
            })
            .flatten()
            .collect();
        Self(offers)
    }

    /// Tous les effets offerts.
    #[must_use]
    pub fn all(&self) -> &[Offer] {
        &self.0
    }

    /// L'offre de l'effet que `applied` nomme ; `None` si son extension
    /// manque ou ne l'apporte plus.
    #[must_use]
    pub fn find(&self, applied: &ExtensionEffect) -> Option<&Offer> {
        self.0
            .iter()
            .find(|offer| offer.extension == applied.extension && offer.effect.id == applied.effect)
    }
}
