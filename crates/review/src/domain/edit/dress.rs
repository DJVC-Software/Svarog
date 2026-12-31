//! L'habillage d'un titre depuis la carte « Style du texte » de l'inspecteur
//! (SV-423) : un modèle, un placement, le gras ou les réglages glissés,
//! chacun par un seul `text_layer_edit { op: "update" }`, sous les règles
//! de `title.rs` — un calque nommé par son identifiant, sans garde.
//!
//! **Ce qui ne part pas** : un gras, des réglages ou un placement que le
//! calque porte déjà. Un modèle part toujours : le calque ne dit pas lequel
//! l'habille, seulement ce qu'il en a gardé.

use svarog_timeline::{Placement, TextPreset};

use super::Edit;
use super::title::{LayerChange, layer, update};
use crate::domain::scene::{ItemId, Knobs, Scene};

/// La couleur d'une ombre que les réglages font naître : un noir à 80 %.
const SHADOW: &str = "#000000cc";

/// Ce que la carte « Style du texte » change d'un calque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dress {
    /// Un modèle de style, posé sur le style en place.
    Preset(TextPreset),
    /// Un placement prêt : une ancre et une position.
    Placement(Placement),
    /// Gras ou maigre.
    Bold(bool),
    /// Les réglages glissés, entiers, et la couleur de l'ombre qu'ils
    /// portent : celle du calque, ou un noir à 80 % s'il n'en avait pas.
    Finish {
        /// Les réglages.
        knobs: Knobs,
        /// La couleur de l'ombre, `"#rrggbbaa"`.
        shadow: String,
    },
}

impl Edit {
    /// L'habillage `dress` du calque `id` ; `None` si la scène ne porte pas
    /// ce calque, ou s'il porte déjà ce gras, ces réglages ou ce
    /// placement.
    #[must_use]
    pub fn dress(scene: &Scene, id: &ItemId, dress: Dress) -> Option<Self> {
        let (_, block) = layer(scene, id)?;
        let title = block.title.as_ref();
        let held = match &dress {
            Dress::Preset(_) => false,
            Dress::Placement(placement) => title.and_then(|it| it.placement) == Some(*placement),
            Dress::Bold(bold) => title.is_some_and(|it| it.bold) == *bold,
            Dress::Finish { knobs, .. } => title.map_or(Knobs::NEUTRAL, |it| it.knobs) == *knobs,
        };
        (!held).then(|| update(id, LayerChange::Dress(dress), Vec::new()))
    }

    /// Les réglages `knobs` du calque `id`, sous la couleur d'ombre qu'il
    /// porte ; `None` dans les cas de [`Edit::dress`].
    #[must_use]
    pub fn finish(scene: &Scene, id: &ItemId, knobs: Knobs) -> Option<Self> {
        let (_, block) = layer(scene, id)?;
        let color = block.title.as_ref().and_then(|it| it.shadow_color.clone());
        let shadow = color.unwrap_or_else(|| SHADOW.to_owned());
        Self::dress(scene, id, Dress::Finish { knobs, shadow })
    }
}
