//! Les effets que les extensions actives offrent aux clips (SV-510), tels
//! que la carte « Effets d'extension » de l'inspecteur les propose : le nom
//! et le titre de leur extension, et leur définition jugée. Et leurs
//! générateurs de médias (SV-513), que « Nouveau média généré… » propose
//! et dont la carte « Généré par … » dessine les paramètres. Et leurs
//! transitions (SV-552, `offers/passages.rs`).
//!
//! Le serveur tient le même livre de son côté (`cmd/svarog-mcp/src/
//! effects.rs`), lu des mêmes dossiers ; c'est lui qui juge et qui rend.
//! La fenêtre ne s'en sert que pour dessiner les réglages et dire un
//! effet manquant.

use svarog_media::generated::GeneratorSpec;
use svarog_render::EffectDef;
use svarog_timeline::{EffectToken, ExtensionEffect};

use super::catalog::Found;

mod passages;

pub use passages::Passage;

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

/// Un générateur offert (SV-513).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maker {
    /// Le nom de l'extension, celui que la recette garde.
    pub extension: String,
    /// Le titre de l'extension, celui de la carte « Généré par … ».
    pub owner: String,
    /// Ce que le générateur est.
    pub spec: GeneratorSpec,
}

/// Les effets et les générateurs offerts, dans l'ordre des extensions
/// puis de leurs manifestes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offers {
    effects: Vec<Offer>,
    makers: Vec<Maker>,
    transitions: Vec<Passage>,
}

impl Offers {
    /// Les effets, les générateurs et les transitions des extensions
    /// valides de `actives`.
    #[must_use]
    pub fn of(actives: &[Found]) -> Self {
        let manifests = || {
            actives
                .iter()
                .filter_map(|found| found.manifest.as_ref().ok())
        };
        let effects = manifests()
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
        let makers = manifests()
            .flat_map(|manifest| {
                manifest.generators.iter().map(|spec| Maker {
                    extension: manifest.name.clone(),
                    owner: manifest.title.clone(),
                    spec: spec.clone(),
                })
            })
            .collect();
        Self {
            effects,
            makers,
            transitions: passages::of(manifests()),
        }
    }

    /// Tous les effets offerts.
    #[must_use]
    pub fn all(&self) -> &[Offer] {
        &self.effects
    }

    /// L'offre de l'effet que `applied` nomme ; `None` si son extension
    /// manque ou ne l'apporte plus.
    #[must_use]
    pub fn find(&self, applied: &ExtensionEffect) -> Option<&Offer> {
        self.effects
            .iter()
            .find(|offer| offer.extension == applied.extension && offer.effect.id == applied.effect)
    }

    /// Tous les générateurs offerts.
    #[must_use]
    pub fn makers(&self) -> &[Maker] {
        &self.makers
    }

    /// Le générateur `generator` de l'extension `extension` ; `None` si
    /// elle manque ou ne l'apporte plus.
    #[must_use]
    pub fn maker(&self, extension: &str, generator: &str) -> Option<&Maker> {
        self.makers
            .iter()
            .find(|maker| maker.extension == extension && maker.spec.id == generator)
    }
}
