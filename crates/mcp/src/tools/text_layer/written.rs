//! Le style, l'ancre, la position et les gestes d'un calque dans les mots
//! de l'outil (SV-423, SV-427), pour `timeline_inspect` : ce que `text_layer_edit` lit, l'agent
//! le relit sous la même forme et le recopie sans conversion.
//!
//! Chaque champ est toujours là — `null`, `false` ou `0` quand le calque
//! n'en porte pas —, pour qu'un champ qui apparaît et disparaît ne soit pas
//! un champ que l'agent teste deux fois.

use serde_json::{Value, json};
use svarog_timeline::{Align, Anchor, Animation, Ratio, TextLayer, TextStyle};

/// Le style, l'ancre et la position de `layer`, sous leurs noms.
pub(crate) fn placed_style(layer: &TextLayer) -> [(&'static str, Value); 5] {
    let (x, y) = layer.position();
    [
        ("style", style(&layer.style)),
        ("anchor", json!(anchor(layer.anchor))),
        ("position", json!({ "x": fraction(x), "y": fraction(y) })),
        ("entrance", moved(layer.motion.entrance)),
        ("exit", moved(layer.motion.exit)),
    ]
}

/// Un geste comme `create` le lit, sa durée en `"num/den"` ; `null` sans
/// geste (SV-427).
fn moved(animation: Option<Animation>) -> Value {
    animation.map_or(Value::Null, |animation| {
        let duration = animation.duration();
        json!({
            "kind": animation.kind,
            "duration": format!("{}/{}", duration.num(), duration.den()),
        })
    })
}

/// Le style, champ par champ, comme `create` le lit.
fn style(style: &TextStyle) -> Value {
    let finish = style.finish;
    json!({
        "font_family": style.font_family,
        "size_px": style.size_px,
        "color": style.color.to_string(),
        "outline": style.outline.map(|outline| json!({
            "color": outline.color.to_string(),
            "width_px": outline.width_px,
        })),
        "background": style.background.map(|color| color.to_string()),
        "align": align(style.align),
        "bold": finish.bold,
        "shadow": finish.shadow.map(|shadow| json!({
            "color": shadow.color.to_string(),
            "offset_x_px": shadow.offset_x_px,
            "offset_y_px": shadow.offset_y_px,
            "blur_px": shadow.blur_px,
        })),
        "line_spacing_px": finish.line_spacing_px,
        "box_padding_px": finish.box_padding_px,
        "box_radius_px": finish.box_radius_px,
        "box_outline": finish.box_outline.map(|outline| json!({
            "color": outline.color.to_string(),
            "width_px": outline.width_px,
        })),
    })
}

/// Une fraction de l'image, en `"num/den"`.
fn fraction(value: Ratio) -> String {
    format!("{}/{}", value.num(), value.den())
}

const fn align(align: Align) -> &'static str {
    match align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
    }
}

const fn anchor(anchor: Anchor) -> &'static str {
    match anchor {
        Anchor::TopLeft => "top_left",
        Anchor::TopCenter => "top_center",
        Anchor::TopRight => "top_right",
        Anchor::CenterLeft => "center_left",
        Anchor::Center => "center",
        Anchor::CenterRight => "center_right",
        Anchor::BottomLeft => "bottom_left",
        Anchor::BottomCenter => "bottom_center",
        Anchor::BottomRight => "bottom_right",
    }
}
