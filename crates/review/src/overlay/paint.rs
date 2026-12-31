//! Un titre peint en pixels du cadre (SV-470), dans l'ordre où le graphe en
//! pose les nœuds (`render/compile/text.rs`) : les fonds arrondis, l'ombre
//! douce, puis chaque passe — son fond droit et son ombre franche si elle
//! les porte, son trait, ses glyphes.
//!
//! **Le trait est celui du « stroker » de `FreeType`** que `drawtext` prend :
//! un contour de `borderw` pixels de part et d'autre du tracé, aux joints
//! ronds ; les glyphes se posent ensuite par-dessus. **L'ombre franche** est
//! la seule encre des glyphes, décalée ; **l'ombre douce**, leur silhouette
//! contour compris, floutée d'un écart-type de la moitié de son flou, comme
//! le `gblur` de `shade.rs`. **Un fond arrondi** est le rectangle du bloc
//! élargi de sa marge, aux coins du rayon que l'ouverture morphologique de
//! `rounded.rs` lui donne.
//!
//! L'image est en RGBA prémultiplié : ce que vello rend, ce qu'egui charge.

use svarog_render::{Pass, Rounded, TextPlan};
use svarog_timeline::{Rgba, Shadow};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Cap, Join, Rect, RoundedRect, Shape as _, Stroke};
use vello_cpu::{Pixmap, RenderContext, Resources};

use super::blur::blurred;
use super::layout::Laid;

/// Une image de titre et où elle se pose : son coin haut gauche, en pixels
/// du cadre, et sa taille.
#[derive(Clone)]
pub struct Sprite {
    pub rgba: Vec<u8>,
    pub size: [usize; 2],
    pub origin: (f64, f64),
}

impl std::fmt::Debug for Sprite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sprite")
            .field("size", &self.size)
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

/// Ce que l'on peint : le plan du calque, son texte posé, le coin haut
/// gauche de son bloc dans le cadre.
pub struct Canvas<'a> {
    pub plan: &'a TextPlan,
    pub laid: &'a Laid,
    pub block: (f64, f64),
}

/// `canvas` peint.
pub fn paint(canvas: &Canvas<'_>) -> Option<Sprite> {
    let margin = margin(canvas.plan).ceil();
    let width = canvas.laid.width + 2.0 * margin;
    let height = canvas.laid.height + 2.0 * margin;
    let size = (side(width)?, side(height)?);
    let local = Affine::translate((margin, margin));
    let glyphs = local * canvas.laid.glyphs.clone();
    let block = Rect::new(
        margin,
        margin,
        margin + canvas.laid.width,
        margin + canvas.laid.height,
    );
    let mut layers = vec![boxes(canvas.plan, block, size)];
    if let Some(shadow) = canvas.plan.soft {
        let first = canvas.plan.passes.first().copied();
        let stroke = first.and_then(|pass| pass.stroke).map(|(width, _)| width);
        layers.push(soft(&glyphs, shadow, stroke, size));
    }
    for pass in &canvas.plan.passes {
        layers.push(passed((&glyphs, block), canvas.plan, *pass, size));
    }
    let rgba = stacked(layers);
    Some(Sprite {
        rgba,
        size: [usize::from(size.0), usize::from(size.1)],
        origin: (canvas.block.0 - margin, canvas.block.1 - margin),
    })
}

/// Ce qui déborde du bloc : les marges des fonds, le trait, l'ombre et son
/// flou, et ce qu'un glyphe dépasse de sa ligne.
fn margin(plan: &TextPlan) -> f64 {
    let style = &plan.layer.style;
    let padding = plan.boxes.iter().map(|it| it.padding).max().unwrap_or(0);
    let square = style.background.map_or(0, |_| style.finish.box_padding_px);
    let stroke = plan
        .passes
        .iter()
        .filter_map(|it| it.stroke)
        .map(|it| it.0)
        .max();
    let stroke = f64::from(stroke.unwrap_or(0));
    let shadow = |it: Shadow| {
        let reach = it
            .offset_x_px
            .unsigned_abs()
            .max(it.offset_y_px.unsigned_abs());
        f64::from(reach) + 1.5 * f64::from(it.blur_px) + stroke
    };
    let shadows = [plan.soft, style.finish.shadow].into_iter().flatten();
    let shade = shadows.map(shadow).fold(0.0, f64::max);
    let overhang = f64::from(style.size_px) / 4.0 + 4.0;
    f64::from(padding.max(square)).max(stroke).max(shade) + overhang
}

/// Un côté d'image en pixels, s'il tient dans ce que vello peint.
pub(super) fn side(length: f64) -> Option<u16> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "borné"
    )]
    let pixels = length.ceil().clamp(1.0, f64::from(u16::MAX)) as u16;
    (length < f64::from(u16::MAX)).then_some(pixels)
}

/// Une toile vierge de `size`.
pub(super) fn context(size: (u16, u16)) -> RenderContext {
    RenderContext::new(size.0, size.1)
}

/// `context` rendu en pixels prémultipliés.
pub(super) fn rendered(context: &RenderContext, size: (u16, u16)) -> Vec<u8> {
    let mut pixmap = Pixmap::new(size.0, size.1);
    context.render(&mut pixmap, &mut Resources::new());
    pixmap.data_as_u8_slice().to_vec()
}

/// La couleur `color` pour vello.
pub(super) fn ink(color: Rgba) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(color.r, color.g, color.b, color.a)
}

/// Les fonds arrondis de `plan` autour de `block`.
fn boxes(plan: &TextPlan, block: Rect, size: (u16, u16)) -> Vec<u8> {
    let mut context = context(size);
    for boxed in &plan.boxes {
        context.set_paint(ink(boxed.color));
        context.fill_path(&rounded(block, *boxed));
    }
    rendered(&context, size)
}

/// Le fond `boxed` autour de `block`.
fn rounded(block: Rect, boxed: Rounded) -> BezPath {
    let grown = block.inflate(f64::from(boxed.padding), f64::from(boxed.padding));
    RoundedRect::from_rect(grown, f64::from(boxed.radius)).to_path(0.1)
}

/// L'ombre douce `shadow` des glyphes, contour de `stroke` compris.
fn soft(glyphs: &BezPath, shadow: Shadow, stroke: Option<u16>, size: (u16, u16)) -> Vec<u8> {
    let mut context = context(size);
    let shifted = (f64::from(shadow.offset_x_px), f64::from(shadow.offset_y_px));
    context.set_transform(Affine::translate(shifted));
    context.set_paint(ink(shadow.color));
    if let Some(width) = stroke {
        context.set_stroke(round(width));
        context.stroke_path(glyphs);
    }
    context.fill_path(glyphs);
    let sigma = f64::from(shadow.blur_px.max(1)) / 2.0;
    blurred(
        &rendered(&context, size),
        (size.0.into(), size.1.into()),
        sigma,
    )
}

/// Le trait de `FreeType` de `width` pixels de part et d'autre.
pub(super) fn round(width: u16) -> Stroke {
    Stroke::new(2.0 * f64::from(width))
        .with_join(Join::Round)
        .with_caps(Cap::Round)
}

/// La passe `pass` de `plan` : son fond et son ombre si elle les porte, son
/// trait, puis les glyphes.
fn passed(
    (glyphs, block): (&BezPath, Rect),
    plan: &TextPlan,
    pass: Pass,
    size: (u16, u16),
) -> Vec<u8> {
    let style = &plan.layer.style;
    let mut context = context(size);
    if pass.dressed {
        if let Some(fill) = style.background {
            let padding = f64::from(style.finish.box_padding_px);
            context.set_paint(ink(fill));
            context.fill_rect(&block.inflate(padding, padding));
        }
        if let Some(shadow) = style.finish.shadow {
            let shifted = (f64::from(shadow.offset_x_px), f64::from(shadow.offset_y_px));
            context.set_transform(Affine::translate(shifted));
            context.set_paint(ink(shadow.color));
            context.fill_path(glyphs);
            context.set_transform(Affine::IDENTITY);
        }
    }
    if let Some((width, color)) = pass.stroke {
        context.set_stroke(round(width));
        context.set_paint(ink(color));
        context.stroke_path(glyphs);
    }
    context.set_paint(ink(style.color));
    context.fill_path(glyphs);
    rendered(&context, size)
}

/// Les couches `layers`, du dessous au dessus, posées l'une sur l'autre.
pub(super) fn stacked(layers: Vec<Vec<u8>>) -> Vec<u8> {
    let mut layers = layers.into_iter();
    let Some(mut base) = layers.next() else {
        return Vec::new();
    };
    for layer in layers {
        for (under, over) in base
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(layer.as_chunks::<4>().0)
        {
            let keep = 255 - u16::from(over[3]);
            for (low, high) in under.iter_mut().zip(over) {
                let mixed = u16::from(*high) + (u16::from(*low) * keep + 127) / 255;
                *low = u8::try_from(mixed.min(255)).unwrap_or(u8::MAX);
            }
        }
    }
    base
}
