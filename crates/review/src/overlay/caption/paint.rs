//! Une ligne de sous-titres peinte comme libass la compose (SV-479) :
//! l'ombre franche, puis le bord — le contour, ou la boîte d'un
//! `BorderStyle: 3` —, puis les glyphes.
//!
//! **Le contour est celui du « stroker » de `FreeType`**, que libass prend
//! comme `drawtext` : `Outline` pixels de part et d'autre du tracé, aux
//! joints ronds (`paint.rs`). **L'ombre franche** est la silhouette du
//! texte et de son bord, décalée de sa profondeur vers le bas et la
//! droite. **La boîte** couvre la ligne, de l'ascendante à la descendante,
//! élargie de sa marge.
//!
//! **L'ombre douce est une couche à part** : la silhouette dans sa couleur,
//! contour compris, décalée, floutée par `\blur`. libass y lit le rayon où
//! la gaussienne tombe à un deux-cent-cinquante-sixième de son sommet :
//! un écart-type de `blur / √(2 ln 256)`.

use svarog_render::{CaptionDress, CaptionShade, Edge};
use svarog_timeline::Rgba;
use vello_cpu::kurbo::{Affine, BezPath, Rect, Shape as _};

use super::super::blur::blurred;
use super::super::paint::{Sprite, context, ink, rendered, round, side, stacked};
use super::place::Placed;

/// Ce qu'on peint du texte : sa tenue, et l'encre de ses glyphes — celle de
/// la tenue, ou l'accent du mot dit.
pub struct Ink<'a> {
    pub dress: &'a CaptionDress,
    pub fill: Rgba,
}

/// `placed` peint dans `coat`.
pub fn face(placed: &Placed, coat: &Ink<'_>) -> Option<Sprite> {
    let dress = coat.dress;
    let (edge, padding) = match dress.edge {
        Edge::Outline { width, .. } => (width, 0),
        Edge::Box { padding, .. } => (0, padding),
        Edge::Bare => (0, 0),
    };
    let depth = dress.shadow.map_or(0, |(depth, _)| depth);
    let reach = f64::from(edge.max(padding)) + f64::from(depth) + 2.0;
    let (bounds, size) = frame(placed, reach)?;
    let local = Affine::translate((-bounds.x0, -bounds.y0));
    let glyphs = local * placed.glyphs.clone();
    let line = local.transform_rect_bbox(placed.line);
    let mut layers = Vec::new();
    if let Some((depth, color)) = dress.shadow {
        let shifted = Affine::translate((f64::from(depth), f64::from(depth)));
        layers.push(silhouette(&(shifted * glyphs.clone()), dress, color, size));
    }
    let mut context = context(size);
    match dress.edge {
        Edge::Outline { width, color } => {
            context.set_stroke(round(width));
            context.set_paint(ink(color));
            context.stroke_path(&glyphs);
        }
        Edge::Box { padding, color } => {
            let pad = f64::from(padding);
            context.set_paint(ink(color));
            context.fill_rect(&line.inflate(pad, pad));
        }
        Edge::Bare => {}
    }
    context.set_paint(ink(coat.fill));
    context.fill_path(&glyphs);
    layers.push(rendered(&context, size));
    Some(sprite(stacked(layers), size, bounds))
}

/// L'ombre douce `shade` de `placed`.
pub fn shade(placed: &Placed, shade: &CaptionShade) -> Option<Sprite> {
    let sigma = f64::from(shade.blur) / (2.0 * 256_f64.ln()).sqrt();
    let reach = f64::from(shade.width) + (sigma * 3.0).ceil() + 2.0;
    let shifted = Affine::translate((f64::from(shade.offset.0), f64::from(shade.offset.1)));
    let moved = Placed {
        glyphs: shifted * placed.glyphs.clone(),
        line: shifted.transform_rect_bbox(placed.line),
    };
    let (bounds, size) = frame(&moved, reach)?;
    let glyphs = Affine::translate((-bounds.x0, -bounds.y0)) * moved.glyphs;
    let mut context = context(size);
    context.set_paint(ink(shade.color));
    if shade.width > 0 {
        context.set_stroke(round(shade.width));
        context.stroke_path(&glyphs);
    }
    context.fill_path(&glyphs);
    let mut rgba = rendered(&context, size);
    if shade.blur > 0 {
        rgba = blurred(&rgba, (size.0.into(), size.1.into()), sigma);
    }
    Some(sprite(rgba, size, bounds))
}

/// La silhouette des glyphes `glyphs` et de leur contour, dans `color`.
fn silhouette(glyphs: &BezPath, dress: &CaptionDress, color: Rgba, size: (u16, u16)) -> Vec<u8> {
    let mut context = context(size);
    context.set_paint(ink(color));
    if let Edge::Outline { width, .. } = dress.edge {
        context.set_stroke(round(width));
        context.stroke_path(glyphs);
    }
    context.fill_path(glyphs);
    rendered(&context, size)
}

/// Le rectangle de pixels entiers qui couvre `placed` élargi de `reach`, et
/// sa taille ; `None` s'il ne tient pas dans ce que vello peint.
fn frame(placed: &Placed, reach: f64) -> Option<(Rect, (u16, u16))> {
    let ink = placed.glyphs.bounding_box().union(placed.line);
    let grown = ink.inflate(reach, reach);
    let bounds = Rect::new(
        grown.x0.floor(),
        grown.y0.floor(),
        grown.x1.ceil(),
        grown.y1.ceil(),
    );
    Some((bounds, (side(bounds.width())?, side(bounds.height())?)))
}

/// L'image `rgba` de `size`, posée au coin de `bounds`.
fn sprite(rgba: Vec<u8>, size: (u16, u16), bounds: Rect) -> Sprite {
    Sprite {
        rgba,
        size: [usize::from(size.0), usize::from(size.1)],
        origin: (bounds.x0, bounds.y0),
    }
}
