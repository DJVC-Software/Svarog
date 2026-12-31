//! Le texte posé en un geste (SV-426) : une vignette du panneau « Texte »
//! pose un calque déjà habillé de son modèle, et le geste du moniteur le
//! déplace et le grandit, chaque fois par un seul `text_layer_edit`.
//!
//! **Un modèle part avec le `create`** : le serveur l'applique avant les
//! champs nommés du style, qui ne nomment que la police, le corps, la
//! couleur et l'alignement de tout titre de la fenêtre ; le modèle garde
//! la police et le corps, et règle le reste.
//!
//! **Le cadre part entier** : la position et le corps, dans un seul
//! `update`, sans garde — ni l'une ni l'autre ne dépend de l'intervalle
//! que la scène montre.

use svarog_timeline::{Ratio, TextPreset, Timecode};

use super::title::{layer, update};
use super::{Edit, LayerChange, LayerOp, Op};
use crate::domain::scene::{ItemId, Scene};

/// Le texte d'un calque posé depuis le panneau, à remplacer d'un
/// double-clic sur le moniteur.
const LETTERED: &str = "Ton texte";

impl Edit {
    /// La vignette `preset` : un calque de trois secondes à `at`, sur la
    /// première piste de titres, à la police `family`, habillé du modèle ;
    /// `None` sans piste de titres.
    #[must_use]
    pub fn letter(scene: &Scene, at: Timecode, family: &str, preset: TextPreset) -> Option<Self> {
        let mut edit = Self::title(scene, at, family)?;
        if let Op::Layer(LayerOp::Create {
            content,
            preset: chosen,
            ..
        }) = &mut edit.op
        {
            LETTERED.clone_into(content);
            *chosen = Some(preset);
        }
        Some(edit)
    }

    /// Les mots `words` d'un résultat du fil Générer (SV-473) : un titre
    /// de trois secondes à `at`, comme `Titre`, qui les porte ; `None`
    /// sans piste de titres.
    #[must_use]
    pub fn words(scene: &Scene, at: Timecode, family: &str, words: String) -> Option<Self> {
        let mut edit = Self::title(scene, at, family)?;
        if let Op::Layer(LayerOp::Create { content, .. }) = &mut edit.op {
            *content = words;
        }
        Some(edit)
    }

    /// Le calque `id` posé en `position`, au corps `size` ; `None` si la
    /// scène ne le porte pas, ou s'il y est déjà ainsi.
    #[must_use]
    pub fn reframe(
        scene: &Scene,
        id: &ItemId,
        position: (Ratio, Ratio),
        size: u16,
    ) -> Option<Self> {
        let (_, block) = layer(scene, id)?;
        let unchanged = block
            .title
            .as_ref()
            .is_some_and(|title| title.position == position && title.knobs.size == size);
        let change = LayerChange::Frame { position, size };
        (!unchanged).then(|| update(id, change, Vec::new()))
    }
}
