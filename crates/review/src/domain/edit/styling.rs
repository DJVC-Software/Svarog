//! Un préréglage de titre écrit par un fournisseur (SV-473) : police,
//! corps, couleurs, gras, contour, ombre, fond, entrée et sortie, tout ce
//! que le rendu d'un calque sait faire, et rien d'autre. Il se pose d'un
//! clic sur les titres choisis, par un seul `text_layer_edit` : un
//! `update` pour un titre, un `batch` pour plusieurs, qu'un Ctrl+Z défait
//! d'un coup.
//!
//! **Il s'écrit en entier** : chaque champ du style est nommé, `"none"`
//! pour un contour, un fond ou une ombre absents, de sorte qu'un titre
//! habillé avant ne garde rien de son ancien habillage. Seule la police
//! reste celle du titre quand le préréglage n'en nomme pas.

use serde::{Deserialize, Serialize};
use svarog_timeline::{Rgba, TextMotion};

use super::title::{LayerChange, layer, update};
use super::{Edit, Op};
use crate::domain::scene::{ItemId, Scene};

/// Un contour : sa couleur et son épaisseur, en pixels de l'image rendue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    /// Sa couleur.
    pub color: Rgba,
    /// Son épaisseur.
    pub width_px: u16,
}

/// Une ombre portée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cast {
    /// Sa couleur, opacité comprise.
    pub color: Rgba,
    /// Son décalage vers la droite.
    pub offset_x_px: i16,
    /// Son décalage vers le bas.
    pub offset_y_px: i16,
    /// Son flou.
    pub blur_px: u16,
}

/// Un fond plein sous le texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plate {
    /// Sa couleur.
    pub color: Rgba,
    /// Sa marge autour du texte.
    pub padding_px: u16,
    /// Le rayon de ses coins.
    pub radius_px: u16,
}

/// Un préréglage de titre, déjà jugé dans les limites du rendu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Styling {
    /// Le nom qu'il porte dans le fil et le panneau « Textes ».
    pub name: String,
    /// La famille de police ; celle du titre quand il n'en nomme pas.
    pub font_family: Option<String>,
    /// Le corps.
    pub size_px: u16,
    /// La couleur des glyphes.
    pub color: Rgba,
    /// Glyphes gras.
    pub bold: bool,
    /// Le contour des glyphes.
    pub outline: Option<Stroke>,
    /// L'ombre portée.
    pub shadow: Option<Cast>,
    /// Le fond ; il exclut contour et ombre (SV-478).
    pub plate: Option<Plate>,
    /// L'entrée et la sortie.
    pub motion: TextMotion,
}

impl Edit {
    /// `styling` posé sur chacun des titres `ids` que `scene` porte, dans
    /// leur ordre ; `None` si aucun n'est un titre de la scène.
    #[must_use]
    pub fn style_titles(scene: &Scene, ids: &[ItemId], styling: &Styling) -> Option<Self> {
        let mut ops: Vec<Op> = ids
            .iter()
            .filter(|id| layer(scene, id).is_some())
            .map(|id| {
                let change = LayerChange::Styling(Box::new(styling.clone()));
                update(id, change, Vec::new()).op
            })
            .collect();
        let op = match ops.len() {
            0 => return None,
            1 => ops.remove(0),
            _ => Op::Batch(ops),
        };
        Some(Self {
            op,
            guard: Vec::new(),
        })
    }
}
