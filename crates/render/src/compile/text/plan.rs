//! Le plan d'un calque texte (SV-470) : ce que les nœuds du graphe en
//! dessinent, dit à qui le dessine ailleurs.
//!
//! La fenêtre de revue pose elle-même les titres pendant la lecture, par-dessus
//! des morceaux rendus sans eux. Elle lit ici les règles mêmes du graphe, et
//! non une copie : la police et son gras (`resolve_bold`, sinon simulé), les
//! règles de style du rendu (`dress.rs`), les passes (`pass.rs`), les fonds
//! arrondis (`rounded.rs`) et l'ombre douce (`shade.rs`). Un changement de
//! règle vaut ainsi des deux côtés.

use std::path::PathBuf;

use svarog_timeline::{Shadow, TextLayer};

use crate::domain::Error;
use crate::fonts::FontIndex;

use super::dress::dressed;
use super::pass::{Pass, passes};
use super::rounded::{Rounded, rounded};

/// Ce qui dessine un calque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPlan {
    /// Le calque tel qu'il se dessine : les règles du rendu posées sur son
    /// style, sans ce que d'autres nœuds dessinent — le fond droit sous un
    /// fond arrondi, l'ombre franche sous une ombre douce.
    pub layer: TextLayer,
    /// Le fichier de sa police, gras compris quand la famille en a un.
    pub font: PathBuf,
    /// Les passes du texte, dans l'ordre où elles se posent.
    pub passes: Vec<Pass>,
    /// Les fonds arrondis, du dessous au dessus, posés sous le texte.
    pub boxes: Vec<Rounded>,
    /// L'ombre douce, posée sous le texte et sur les fonds.
    pub soft: Option<Shadow>,
}

/// Le plan de `layer`, sa police lue dans `fonts`.
///
/// # Errors
///
/// [`Error::FontNotFound`] si l'index ne connaît pas la famille du calque.
pub fn text_plan(layer: &TextLayer, fonts: &FontIndex) -> Result<TextPlan, Error> {
    let mut drawn = layer.clone();
    drawn.style = dressed(&layer.style);
    let family = &drawn.style.font_family;
    let bold = drawn
        .style
        .finish
        .bold
        .then(|| fonts.resolve_bold(family))
        .flatten();
    let font = bold
        .or_else(|| fonts.resolve(family))
        .ok_or(Error::FontNotFound { layer: layer.id })?;
    let faux = drawn.style.finish.bold && bold.is_none();
    let boxes = rounded(&drawn.style);
    let soft = drawn.style.finish.shadow.filter(|s| s.blur_px > 0);
    if !boxes.is_empty() {
        drawn.style.background = None;
    }
    if soft.is_some() {
        drawn.style.finish.shadow = None;
    }
    Ok(TextPlan {
        passes: passes(&drawn.style, faux),
        font: font.to_path_buf(),
        layer: drawn,
        boxes,
        soft,
    })
}
