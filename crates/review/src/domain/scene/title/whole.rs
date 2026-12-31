//! Le calque entier qu'une page de `timeline_inspect` décrit (SV-470) :
//! les morceaux de la lecture arrivent sans titres, et le moniteur les
//! dessine de ce calque, en attache enfant comme en partagée.
//!
//! **Tout le style, ou rien** : une famille, une couleur ou un alignement
//! absents, et le calque reste à `None` plutôt que d'en dessiner un faux.
//! Seul un serveur d'avant SV-423 les tait, et celui-là ne connaît pas
//! `live_text` : ses morceaux portent leurs titres, et sa réponse sans
//! `texts` dit au moniteur de n'en poser aucun.

use serde::Deserialize;
use svarog_timeline::{
    Align, Finish, LayerId, Outline, Rgba, Shadow, TextLayer, TextMotion, TextStyle, TimeRange,
};

use super::{ItemId, ShadowWire, TitleWire, anchor};

/// Ce que `Title` ne lit pas du style, sous ses noms du fil.
#[derive(Deserialize, Default)]
#[serde(default)]
pub(super) struct RestWire {
    font_family: Option<String>,
    color: Option<Rgba>,
    outline: Option<Outline>,
    background: Option<Rgba>,
    align: Option<AlignWire>,
    box_radius_px: u16,
    box_outline: Option<Outline>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AlignWire {
    Left,
    Center,
    Right,
}

/// Le calque `id` sur `span`, au texte `content`, que `wire` habille ;
/// `None` si le fil tait une part du style.
pub(super) fn layer(
    wire: &TitleWire,
    id: &ItemId,
    span: TimeRange,
    content: &str,
) -> Option<TextLayer> {
    let raw: u64 = id.0.parse().ok()?;
    let id: LayerId = serde_json::from_value(serde_json::Value::from(raw)).ok()?;
    let mut layer = TextLayer::new(id, span, content, style(wire)?).ok()?;
    layer.anchor = anchor(wire.anchor);
    layer.set_position(wire.position.x, wire.position.y).ok()?;
    layer.motion = TextMotion {
        entrance: wire.entrance,
        exit: wire.exit,
    };
    Some(layer)
}

/// Le style entier que `wire` écrit.
fn style(wire: &TitleWire) -> Option<TextStyle> {
    let style = &wire.style;
    let rest = &style.rest;
    let shadow = match &style.shadow {
        Some(shadow) => Some(shaded(shadow)?),
        None => None,
    };
    Some(TextStyle {
        font_family: rest.font_family.clone()?,
        size_px: style.size_px,
        color: rest.color?,
        outline: rest.outline,
        background: rest.background,
        align: match rest.align? {
            AlignWire::Left => Align::Left,
            AlignWire::Center => Align::Center,
            AlignWire::Right => Align::Right,
        },
        finish: Finish {
            bold: style.bold,
            shadow,
            line_spacing_px: style.line_spacing_px,
            box_padding_px: style.box_padding_px,
            box_radius_px: rest.box_radius_px,
            box_outline: rest.box_outline,
        },
    })
}

fn shaded(wire: &ShadowWire) -> Option<Shadow> {
    Some(Shadow {
        color: wire.color.parse().ok()?,
        offset_x_px: wire.offset_x_px,
        offset_y_px: wire.offset_y_px,
        blur_px: wire.blur_px,
    })
}

#[cfg(test)]
mod tests;
