//! Les modèles de style d'un titre (SV-423) : des apparences prêtes,
//! celles qu'on voit sur les vidéos courtes, appliquées d'un geste à un
//! calque ou à des sous-titres incrustés.
//!
//! **Un modèle garde la police, le corps et l'alignement** de ce à quoi il
//! s'applique, et règle le reste — couleurs, contour, ombre, fond, gras —
//! **en proportion du corps** : un contour « épais » de `TikTok` n'a pas la
//! même épaisseur en pixels sur un titre de 40 et sur un de 120. La police
//! reste parce qu'elle est celle du poste (`fc-list`), et qu'un modèle qui
//! en nommerait une échouerait là où elle manque ; le corps reste parce
//! que c'est lui qui dit la taille voulue dans le cadre, que le modèle ne
//! connaît pas.
//!
//! **Un fond coupe le contour et l'ombre** (SV-478) : un bandeau plein se
//! lit seul, et trois couches de noir qui ne s'alignent pas — fond,
//! contour, ombre — salissent le bandeau. Un modèle qui pose un fond ne
//! pose donc ni contour ni ombre ; un modèle sans fond appliqué à un calque
//! qui en a un (SV-477) **garde ce fond**, sa marge, son rayon, son contour
//! et la couleur du texte posée dessus, et ne lui ajoute ni contour ni
//! ombre. Ce qu'un appel nomme en plus passe après le modèle et gagne
//! toujours (`mcp`, `changes.rs`).
//!
//! Des entiers seulement : chaque proportion est une division entière,
//! jamais moins d'un pixel.

use serde::{Deserialize, Serialize};

use super::finish::{Finish, Shadow};
use super::{Outline, TextStyle};

use self::recipe::{Recipe, part};

mod recipe;

/// Un modèle de style prêt à l'emploi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum TextPreset {
    /// Blanc, gras, contour noir d'un quinzième du corps, ombre douce : le
    /// sous-titre des vidéos courtes.
    Tiktok,
    /// Blanc, contour cyan, ombre magenta floue.
    Neon,
    /// Blanc sur un fond noir à 70 %, avec sa marge.
    ClassicSubtitle,
    /// Jaune, gras, contour noir et ombre douce : la vignette de `YouTube`.
    YoutubeTitle,
    /// Blanc, une ombre légère et rien d'autre.
    Minimal,
    /// Blanc, gras, contour noir d'un quinzième du corps et ombre douce :
    /// le sous-titre des épisodes.
    Episode,
    /// Texte presque noir sur un fond jaune plein aux coins arrondis, bordé
    /// de noir, sans contour ni ombre : l'étiquette « STEP 1 » (SV-478).
    Badge,
    /// Texte presque noir sur une gélule blanche pleine, sans contour ni
    /// ombre (SV-478).
    Pill,
}

impl TextPreset {
    /// Les huit modèles, dans l'ordre où la fenêtre les montre.
    pub const ALL: [Self; 8] = [
        Self::Tiktok,
        Self::Neon,
        Self::ClassicSubtitle,
        Self::YoutubeTitle,
        Self::Minimal,
        Self::Episode,
        Self::Badge,
        Self::Pill,
    ];

    /// `style` habillé par ce modèle : sa police, son corps et son
    /// alignement gardés, le reste remplacé — sauf le fond qu'un modèle
    /// sans fond trouve en place, qu'il garde (voir l'en-tête).
    #[must_use]
    pub fn apply(self, style: &TextStyle) -> TextStyle {
        let recipe = self.recipe();
        let size = style.size_px;
        let kept = recipe.background.is_none() && style.background.is_some();
        let boxed = recipe.background.is_some() || kept;
        let finish = if kept {
            Finish {
                bold: recipe.bold,
                shadow: None,
                ..style.finish
            }
        } else {
            boxed_finish(&recipe, style)
        };
        TextStyle {
            font_family: style.font_family.clone(),
            size_px: size,
            color: if kept { style.color } else { recipe.color },
            outline: recipe
                .outline
                .filter(|_| !boxed)
                .map(|(color, ratio)| Outline {
                    color,
                    width_px: part(size, ratio),
                }),
            background: recipe.background.or(style.background),
            align: style.align,
            finish,
        }
    }
}

/// L'habillage que `recipe` pose sur `style` : gras, ombre s'il n'a pas de
/// fond, marge, rayon et contour du fond s'il en a un ; l'interligne de
/// `style` gardé.
fn boxed_finish(recipe: &Recipe, style: &TextStyle) -> Finish {
    let size = style.size_px;
    let boxed = recipe.background.is_some();
    let shadow = recipe
        .shadow
        .filter(|_| !boxed)
        .map(|(color, offset, blur)| {
            let offset = i16::try_from(part(size, offset)).unwrap_or(i16::MAX);
            Shadow {
                color,
                offset_x_px: offset,
                offset_y_px: offset,
                blur_px: if blur == 0 { 0 } else { part(size, blur) },
            }
        });
    Finish {
        bold: recipe.bold,
        shadow,
        line_spacing_px: style.finish.line_spacing_px,
        box_padding_px: if boxed { default_box_padding(size) } else { 0 },
        box_radius_px: recipe.radius.map_or(0, |ratio| part(size, ratio)),
        box_outline: recipe.box_outline.map(|(color, ratio)| Outline {
            color,
            width_px: part(size, ratio),
        }),
    }
}

/// La marge d'un fond autour du texte : 0,35 × le corps (SV-478), la
/// marge généreuse d'un bandeau qui ne colle pas aux lettres.
#[must_use]
pub fn default_box_padding(size: u16) -> u16 {
    u16::try_from(u32::from(size) * 35 / 100)
        .unwrap_or(u16::MAX)
        .max(1)
}

#[cfg(test)]
mod tests;
