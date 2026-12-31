//! La mise en page d'un titre comme `drawtext` la fait (SV-470), en pixels
//! du cadre.
//!
//! Mesuré sur ffmpeg 9 (`y_align=text`, son défaut), un fond `box=1` sans
//! marge couvrant exactement le bloc `text_w × text_h` :
//!
//! - **la largeur** est celle de la plus longue ligne, somme des avances
//!   façonnées, arrondie au pixel du dessus — « HEH » en Liberation Sans à
//!   100 : 211,1 donne 212 ;
//! - **le haut du bloc est le haut de l'encre de la première ligne**, et son
//!   bas le bas de l'encre de la dernière ; entre deux lignes de base, la
//!   hauteur de ligne de la police plus l'interligne du calque ;
//! - **une ligne s'aligne dans le bloc** : à gauche, au milieu ou à droite
//!   de `text_w` ; la plume part de la gauche de la ligne, le débord gauche
//!   du premier glyphe compris.
//!
//! `drawtext` ne replie jamais : seuls les sauts de ligne du texte coupent.

use svarog_timeline::Align;
use vello_cpu::kurbo::{Affine, BezPath, Rect, Shape as _};

use super::face::Face;

/// Un texte posé : ses glyphes en un tracé, les y vers le bas, l'origine au
/// coin haut gauche du bloc, et le bloc.
#[derive(Debug, Clone)]
pub struct Laid {
    /// Les glyphes de toutes les lignes.
    pub glyphs: BezPath,
    /// `text_w`.
    pub width: f64,
    /// `text_h`.
    pub height: f64,
}

/// Ce qui règle la mise en page d'un texte : le corps, l'alignement des
/// lignes et l'interligne ajouté, en pixels.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    pub size: f64,
    pub align: Align,
    pub spacing: f64,
}

/// Une ligne façonnée : ses glyphes posés sur sa ligne de base à partir de
/// zéro, sa largeur et le haut et le bas de son encre (y vers le haut).
struct Line {
    path: BezPath,
    width: f64,
    top: f64,
    bottom: f64,
}

/// `text` posé dans `face` sous `setting`.
pub fn lay(face: &Face, text: &str, setting: Setting) -> Laid {
    let lines: Vec<Line> = text
        .split('\n')
        .map(|line| shaped(face, line, setting.size))
        .collect();
    let widest = lines.iter().map(|line| line.width).fold(0.0, f64::max);
    let width = widest.ceil();
    let first = lines.first().map_or(0.0, |line| line.top.ceil());
    let last = lines.last().map_or(0.0, |line| line.bottom.floor());
    let step = face.line_height(setting.size) + setting.spacing;
    #[expect(clippy::cast_precision_loss, reason = "un nombre de lignes")]
    let between = lines.len().saturating_sub(1) as f64 * step;
    let mut glyphs = BezPath::new();
    for (rank, line) in lines.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "un rang de ligne")]
        let baseline = first + rank as f64 * step;
        let left = match setting.align {
            Align::Left => 0.0,
            Align::Center => ((width - line.width) / 2.0).trunc(),
            Align::Right => (width - line.width).trunc(),
        };
        let placed = Affine::translate((left, baseline)) * Affine::scale_non_uniform(1.0, -1.0);
        glyphs.extend(placed * line.path.clone());
    }
    Laid {
        glyphs,
        width,
        height: (between + first - last).max(0.0),
    }
}

/// `line` façonnée au corps `size`.
fn shaped(face: &Face, line: &str, size: f64) -> Line {
    let mut path = BezPath::new();
    let (mut pen, mut top, mut bottom) = (0.0, f64::MIN, f64::MAX);
    for glyph in face.shape(line, size) {
        let outline = face.outline(glyph.glyph, size);
        let at = Affine::translate((pen + glyph.offset.0, glyph.offset.1));
        let placed = at * outline;
        let bounds: Rect = placed.bounding_box();
        if !placed.elements().is_empty() {
            top = top.max(bounds.y1);
            bottom = bottom.min(bounds.y0);
        }
        path.extend(placed);
        pen += glyph.advance;
    }
    if top < bottom {
        (top, bottom) = (0.0, 0.0);
    }
    Line {
        path,
        width: pen,
        top,
        bottom,
    }
}
