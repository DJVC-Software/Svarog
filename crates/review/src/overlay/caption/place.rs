//! Une ligne de sous-titres posée comme libass la pose (SV-479), en pixels
//! du cadre, sur le point que le plan lui donne.
//!
//! **Le corps est celui de libass** : il donne à `usWinAscent +
//! usWinDescent` la hauteur du `Fontsize` écrit (`FT_SIZE_REQUEST_TYPE_
//! REAL_DIM`), si bien que le cadratin vaut le corps demandé à l'arrondi
//! près ; une ligne a pour hauteur l'ascendante plus la descendante.
//!
//! **Une ligne `\an2`** est centrée sur son point par la somme de ses
//! avances façonnées, sans crénage comme libass, et son bas — sa descendante sous la ligne de base —
//! y est posé. **Le mot dit `\an5`** est centré sur le sien, en largeur
//! comme en hauteur, ascendante et descendante mises à son échelle.
//!
//! Le mot dit garde sa place dans la ligne sans s'y voir : ses glyphes,
//! reconnus à l'octet d'où ils viennent, ne s'y tracent pas.

use std::ops::Range;

use svarog_render::{BeatLine, Spot};
use vello_cpu::kurbo::{Affine, BezPath, Rect};

use super::super::face::Face;

/// Les mesures d'une ligne en pixels : le cadratin, l'ascendante et la
/// descendante.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    pub em: f64,
    pub ascent: f64,
    pub descent: f64,
}

/// Les mesures de `face` au `Fontsize` `ass_size`.
pub fn metrics(face: &Face, ass_size: u32) -> Metrics {
    let (ascent, descent) = face.win();
    let em = f64::from(ass_size) / (ascent + descent).max(f64::EPSILON);
    Metrics {
        em,
        ascent: ascent * em,
        descent: descent * em,
    }
}

/// Un texte posé : ses glyphes visibles, et le rectangle de sa ligne —
/// ses avances, de l'ascendante à la descendante.
#[derive(Debug, Clone)]
pub struct Placed {
    pub glyphs: BezPath,
    pub line: Rect,
}

/// Ce qu'on pose : le texte, l'échelle, et les octets qui ne se voient
/// pas.
struct Run<'a> {
    text: &'a str,
    scale: (f64, f64),
    hidden: Option<Range<usize>>,
}

/// La ligne `line` du plan posée dans `face`.
pub fn line(face: &Face, metrics: Metrics, line: &BeatLine) -> Placed {
    let run = Run {
        text: &line.text,
        scale: (1.0, 1.0),
        hidden: line.hidden.clone(),
    };
    let (x, y) = (f64::from(line.at.0), f64::from(line.at.1));
    laid(face, metrics, &run, |width| {
        (x - width / 2.0, y - metrics.descent)
    })
}

/// Le mot dit `spot` du plan posé dans `face`, à son échelle.
pub fn spot(face: &Face, metrics: Metrics, spot: &Spot) -> Placed {
    let scale = (
        f64::from(spot.scale.0) / 100.0,
        f64::from(spot.scale.1) / 100.0,
    );
    let run = Run {
        text: &spot.text,
        scale,
        hidden: None,
    };
    let (x, y) = (f64::from(spot.at.0), f64::from(spot.at.1));
    let lift = (metrics.ascent - metrics.descent) * scale.1 / 2.0;
    laid(face, metrics, &run, |width| (x - width / 2.0, y + lift))
}

/// `run` façonné, posé à la gauche et sur la ligne de base que `origin`
/// tire de sa largeur.
fn laid(
    face: &Face,
    metrics: Metrics,
    run: &Run<'_>,
    origin: impl Fn(f64) -> (f64, f64),
) -> Placed {
    let (sx, sy) = run.scale;
    let shaped = face.shape_unkerned(run.text, metrics.em);
    let width: f64 = shaped.iter().map(|glyph| glyph.advance).sum::<f64>() * sx;
    let (left, baseline) = origin(width);
    let mut glyphs = BezPath::new();
    let mut pen = 0.0;
    for glyph in &shaped {
        let cluster = usize::try_from(glyph.cluster).unwrap_or(usize::MAX);
        let hidden = run.hidden.as_ref().is_some_and(|it| it.contains(&cluster));
        if !hidden {
            let at = (
                left + (pen + glyph.offset.0) * sx,
                baseline - glyph.offset.1 * sy,
            );
            let placed = Affine::translate(at) * Affine::scale_non_uniform(sx, -sy);
            glyphs.extend(placed * face.outline(glyph.glyph, metrics.em));
        }
        pen += glyph.advance;
    }
    let line = Rect::new(
        left,
        baseline - metrics.ascent * sy,
        left + width,
        baseline + metrics.descent * sy,
    );
    Placed { glyphs, line }
}
