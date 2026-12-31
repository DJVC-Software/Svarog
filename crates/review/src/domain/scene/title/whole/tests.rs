//! Le calque entier lu d'une page : tout le style le donne, une part tue
//! le laisse à `None`.

use serde_json::{Value, json};
use svarog_timeline::{Align, Anchor, AnimationKind, Ratio, Rgba};

use super::super::super::page::LayerEntry;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un badge à ombre douce, comme `timeline_inspect` l'écrit.
fn badge() -> Value {
    json!({
        "id": "12", "track_id": "2", "content": "LAVA\nHATES",
        "range": { "start": "1/1", "duration": "3/1" },
        "style": {
            "font_family": "Liberation Sans", "size_px": 80, "color": "#ff0000ff",
            "outline": { "color": "#0000ffff", "width_px": 6 },
            "background": "#ffd700ff", "align": "left", "bold": true,
            "shadow": { "color": "#000000cc", "offset_x_px": 8, "offset_y_px": 8, "blur_px": 6 },
            "line_spacing_px": 4, "box_padding_px": 30, "box_radius_px": 24, "box_outline": null,
        },
        "anchor": "bottom_center", "position": { "x": "1/2", "y": "9/10" },
        "entrance": { "kind": "pop", "duration": "3/25" }, "exit": null,
    })
}

#[test]
fn a_page_with_the_whole_style_gives_the_whole_layer() -> TestResult {
    let entry: LayerEntry = serde_json::from_value(badge())?;
    let title = entry.block.title.ok_or("pas d'habillage")?;
    let layer = title.layer.ok_or("pas de calque")?;
    assert_eq!(layer.content(), "LAVA\nHATES");
    assert_eq!(layer.range, entry.block.span);
    let style = &layer.style;
    assert_eq!(style.font_family, "Liberation Sans");
    assert_eq!(style.color, "#ff0000ff".parse::<Rgba>()?);
    assert_eq!(style.background, Some("#ffd700ff".parse::<Rgba>()?));
    assert_eq!(style.align, Align::Left);
    let finish = style.finish;
    assert_eq!((finish.box_padding_px, finish.box_radius_px), (30, 24));
    assert_eq!(finish.shadow.map(|shadow| shadow.blur_px), Some(6));
    assert_eq!(layer.anchor, Anchor::BottomCenter);
    assert_eq!(layer.position(), (Ratio::new(1, 2)?, Ratio::new(9, 10)?));
    let entrance = layer.motion.entrance.ok_or("pas d'entrée")?;
    assert_eq!(entrance.kind, AnimationKind::Pop);
    Ok(())
}

#[test]
fn a_page_that_hides_the_family_gives_no_layer() -> TestResult {
    let mut wire = badge();
    if let Some(style) = wire["style"].as_object_mut() {
        style.remove("font_family");
    }
    let entry: LayerEntry = serde_json::from_value(wire)?;
    let title = entry.block.title.ok_or("pas d'habillage")?;
    assert_eq!(title.layer, None);
    Ok(())
}
