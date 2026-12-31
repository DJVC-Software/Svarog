//! Les passes `drawtext` d'un calque (SV-423) : une seule d'ordinaire,
//! deux quand un gras simulé doit garder un contour.
//!
//! **Le gras vient d'abord du fichier gras** de la famille, que l'index des
//! polices connaît ([`FontIndex::resolve_bold`](crate::FontIndex::resolve_bold)).
//! Sans lui — une police variable, dont `drawtext` n'ouvre que la graisse
//! par défaut —, le gras se simule par un trait de la couleur du texte
//! autour de chaque glyphe, d'un vingt-quatrième du corps. Un contour
//! demandé passe alors **dessous** : une première passe trace le texte avec
//! un contour élargi de ce trait, son ombre et son fond ; la seconde
//! repose les glyphes épaissis par-dessus, sans ombre ni fond. Mesuré sur
//! ffmpeg 9 : un seul `drawtext` n'a qu'un trait, et le trait de la couleur
//! du texte y effacerait le contour.

use svarog_timeline::{Rgba, TextStyle};

/// Ce qu'une passe dessine autour des glyphes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pass {
    /// Le trait autour des glyphes : épaisseur en pixels et couleur.
    pub stroke: Option<(u16, Rgba)>,
    /// Vrai si la passe porte l'ombre et le fond du calque.
    pub dressed: bool,
}

/// Les passes de `style`, dans l'ordre où elles se posent ; `faux` dit que
/// le gras se simule, faute de fichier gras.
pub(super) fn passes(style: &TextStyle, faux: bool) -> Vec<Pass> {
    let outline = style
        .outline
        .map(|outline| (outline.width_px, outline.color));
    if !(faux && style.finish.bold) {
        return vec![Pass {
            stroke: outline,
            dressed: true,
        }];
    }
    let weight = (style.size_px / 24).max(1);
    let thick = (weight, style.color);
    match outline {
        None => vec![Pass {
            stroke: Some(thick),
            dressed: true,
        }],
        Some((width, color)) => vec![
            Pass {
                stroke: Some((width.saturating_add(weight), color)),
                dressed: true,
            },
            Pass {
                stroke: Some(thick),
                dressed: false,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Align, Finish, Outline};

    use super::*;

    const WHITE: Rgba = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    const BLACK: Rgba = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };

    /// Un titre blanc de 48 pixels, gras, contour noir de 4 si `outlined`.
    fn bold(outlined: bool) -> TextStyle {
        TextStyle {
            font_family: "Noto Sans".to_owned(),
            size_px: 48,
            color: WHITE,
            outline: outlined.then_some(Outline {
                color: BLACK,
                width_px: 4,
            }),
            background: None,
            align: Align::Center,
            finish: Finish {
                bold: true,
                ..Finish::default()
            },
        }
    }

    #[test]
    fn a_real_bold_file_needs_a_single_pass_with_the_outline() {
        assert_eq!(
            passes(&bold(true), false),
            [Pass {
                stroke: Some((4, BLACK)),
                dressed: true
            }]
        );
    }

    #[test]
    fn a_faux_bold_without_outline_strokes_in_the_text_colour() {
        assert_eq!(
            passes(&bold(false), true),
            [Pass {
                stroke: Some((2, WHITE)),
                dressed: true
            }]
        );
    }

    #[test]
    fn a_faux_bold_keeps_its_outline_underneath_in_a_first_pass() {
        assert_eq!(
            passes(&bold(true), true),
            [
                Pass {
                    stroke: Some((6, BLACK)),
                    dressed: true
                },
                Pass {
                    stroke: Some((2, WHITE)),
                    dressed: false
                },
            ]
        );
    }

    #[test]
    fn a_style_that_is_not_bold_is_never_thickened() {
        let mut thin = bold(true);
        thin.finish.bold = false;
        assert_eq!(
            passes(&thin, true),
            [Pass {
                stroke: Some((4, BLACK)),
                dressed: true
            }]
        );
    }
}
