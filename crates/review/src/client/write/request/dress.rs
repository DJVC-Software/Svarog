//! L'habillage d'un titre (SV-423), dans la forme de `text_layer_edit` :
//! un modèle et un placement par leur nom `snake_case`, le gras et les
//! réglages dans un `style` partiel, dont l'outil ne change que les
//! champs nommés.

use serde_json::{Value, json};
use svarog_timeline::Placement;

use crate::domain::{Dress, Height, Highlight, Knobs, preset_name};

/// Le champ de premier niveau qui porte `dress`, et sa valeur.
pub(super) fn field(dress: &Dress) -> (&'static str, Value) {
    match dress {
        Dress::Preset(preset) => ("preset", json!(preset_name(*preset))),
        Dress::Placement(placement) => ("placement", json!(placement_name(*placement))),
        Dress::Bold(bold) => ("style", json!({ "bold": bold })),
        Dress::Finish { knobs, shadow } => ("style", finish(*knobs, shadow)),
    }
}

/// Les hauteurs des sous-titres par passage (SV-486), telles que lues.
pub(super) fn heights(heights: &[Height]) -> Value {
    heights
        .iter()
        .map(|height| json!({ "from": height.from, "to": height.to, "y": height.y }))
        .collect()
}

/// Le surlignage mot à mot des sous-titres (SV-424), tel que lu : sa
/// largeur de ligne comprise, que `subtitles_set` remettrait sinon à 80 %.
pub(super) fn highlight(karaoke: &Highlight) -> Value {
    let mut written = json!({
        "words_per_group": karaoke.words_per_group,
        "accent": karaoke.accent,
        "scale_percent": karaoke.scale_percent,
        "entrance": karaoke.entrance,
        "uppercase": karaoke.uppercase,
        "word_pop": karaoke.word_pop,
    });
    if let Some(width) = karaoke.max_width_percent {
        written["max_width_percent"] = json!(width);
    }
    written
}

/// Les réglages entiers ; une ombre sans décalage est retirée.
fn finish(knobs: Knobs, color: &str) -> Value {
    let shadow = if (knobs.shadow_x, knobs.shadow_y) == (0, 0) {
        json!("none")
    } else {
        json!({
            "color": color,
            "offset_x_px": knobs.shadow_x,
            "offset_y_px": knobs.shadow_y,
        })
    };
    json!({
        "size_px": knobs.size,
        "shadow": shadow,
        "line_spacing_px": knobs.line_spacing,
        "box_padding_px": knobs.box_padding,
    })
}

const fn placement_name(placement: Placement) -> &'static str {
    match placement {
        Placement::Top => "top",
        Placement::UpperThird => "upper_third",
        Placement::Center => "center",
        Placement::LowerThird => "lower_third",
        Placement::Bottom => "bottom",
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::TextPreset;

    use super::*;

    #[test]
    fn a_finish_without_offset_removes_the_shadow() {
        let knobs = Knobs::NEUTRAL;
        let (name, value) = field(&Dress::Finish {
            knobs,
            shadow: "#000000cc".to_owned(),
        });
        assert_eq!(name, "style");
        assert_eq!(value["shadow"], json!("none"));
        assert_eq!(value["size_px"], json!(64));
    }

    #[test]
    fn a_finish_with_an_offset_casts_the_shadow_in_its_color() {
        let knobs = Knobs {
            shadow_x: 4,
            shadow_y: -2,
            ..Knobs::NEUTRAL
        };
        let (_, value) = field(&Dress::Finish {
            knobs,
            shadow: "#ff0000ff".to_owned(),
        });
        let expected = json!({ "color": "#ff0000ff", "offset_x_px": 4, "offset_y_px": -2 });
        assert_eq!(value["shadow"], expected);
    }

    #[test]
    fn a_preset_and_a_placement_are_written_in_snake_case() {
        let preset = field(&Dress::Preset(TextPreset::ClassicSubtitle));
        assert_eq!(preset, ("preset", json!("classic_subtitle")));
        let placement = field(&Dress::Placement(Placement::LowerThird));
        assert_eq!(placement, ("placement", json!("lower_third")));
    }

    #[test]
    fn a_highlight_keeps_its_line_width() {
        let karaoke = Highlight {
            words_per_group: 3,
            accent: "#ffd400ff".to_owned(),
            scale_percent: 120,
            entrance: "pop".to_owned(),
            uppercase: false,
            word_pop: false,
            max_width_percent: Some(60),
        };
        assert_eq!(highlight(&karaoke)["max_width_percent"], json!(60));
    }
}
