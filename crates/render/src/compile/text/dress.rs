//! Les règles de style du rendu d'un titre (SV-478), posées sur le style
//! que le calque porte avant qu'il ne se dessine.
//!
//! - **Le gras est ignoré sur une famille déjà noire** (`Black`, `Heavy`) :
//!   faute de fichier plus gras, il se simulerait par un trait de la couleur
//!   du texte (`pass.rs`) qui colle les lettres et bouche leurs creux.
//! - **Le contour est plafonné** à l'épaisseur au-delà de laquelle les creux
//!   d'une police se bouchent (`outline_cap`), quelle que soit celle que le
//!   calque demande : « STEP » ne devient plus un bloc.
//! - **Le rayon du fond ne dépasse pas la moitié de sa hauteur** : un rayon
//!   plus grand ouvrirait le masque jusqu'à le vider (`rounded.rs`). La
//!   hauteur se compte sur une ligne : le corps et deux marges.
//!
//! Le calque, lui, garde ce qu'il porte : le projet se relit tel qu'il a
//! été écrit, et un rendu avec d'autres règles le relira autrement.

use svarog_timeline::TextStyle;

use crate::domain::{heavy, outline_cap};

/// `style` tel qu'il se dessine.
pub(super) fn dressed(style: &TextStyle) -> TextStyle {
    let mut drawn = style.clone();
    let black = heavy(&style.font_family, None);
    if black {
        drawn.finish.bold = false;
    }
    let cap = u16::try_from(outline_cap(u32::from(style.size_px), black)).unwrap_or(u16::MAX);
    if let Some(outline) = drawn.outline.as_mut() {
        outline.width_px = outline.width_px.min(cap);
    }
    let finish = &mut drawn.finish;
    let half = finish.box_padding_px.saturating_add(style.size_px / 2);
    finish.box_radius_px = finish.box_radius_px.min(half);
    drawn
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Align, Finish, Outline, Rgba};

    use super::*;

    const BLACK: Rgba = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };

    /// Un titre de 96 pixels, gras, contour noir de 12, fond aux coins de
    /// 200 et de marge 34.
    fn title(family: &str) -> TextStyle {
        TextStyle {
            font_family: family.to_owned(),
            size_px: 96,
            color: BLACK,
            outline: Some(Outline {
                color: BLACK,
                width_px: 12,
            }),
            background: Some(BLACK),
            align: Align::Center,
            finish: Finish {
                bold: true,
                box_padding_px: 34,
                box_radius_px: 200,
                ..Finish::default()
            },
        }
    }

    #[test]
    fn bold_is_ignored_on_a_black_family_and_kept_elsewhere() {
        assert!(!dressed(&title("Montserrat Black")).finish.bold);
        assert!(dressed(&title("DejaVu Sans")).finish.bold);
    }

    #[test]
    fn the_outline_is_capped_tighter_on_a_black_family() {
        let width = |family| dressed(&title(family)).outline.map(|o| o.width_px);
        assert_eq!(width("Montserrat Black"), Some(4));
        assert_eq!(width("DejaVu Sans"), Some(9));
    }

    #[test]
    fn the_radius_never_exceeds_half_the_height_of_the_box() {
        assert_eq!(dressed(&title("DejaVu Sans")).finish.box_radius_px, 82);
    }
}
