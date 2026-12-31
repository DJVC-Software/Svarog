//! Les modèles, l'habillage et les placements (SV-423) : ce que `preset`,
//! `shadow`, `bold` et `placement` posent, et ce qu'ils laissent.

use serde_json::json;
use svarog_timeline::{Anchor, Placement, Rgba, Shadow, TextPreset, TrackKind};

use super::{
    TestResult, create_on, created, edit, editing, layer, layer_saying, refused, track_of, written,
};

/// Après les clips, où la piste « Titres » est libre : `[5, 6)`.
const FREE: &str = "5/1";

/// Le tiers inférieur de la fixture, contouré de noir.
const LOWER_THIRD: &str = "Tiers inférieur";

/// Un style de 80 pixels qui ne nomme que la police, le corps et
/// l'alignement.
fn bare_style() -> serde_json::Value {
    json!({ "font_family": "Arial", "size_px": 80, "align": "center" })
}

#[test]
fn create_with_the_tiktok_preset_places_the_style_of_the_preset() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let more = json!({ "preset": "tiktok", "style": bare_style() });
    let response = edit(&mut editor, create_on(&track, FREE, &more))?;
    let placed = created(&editor, &response)?;
    assert_eq!(placed.style, TextPreset::Tiktok.apply(&placed.style));
    assert!(placed.style.finish.bold, "le modèle est gras");
    assert_eq!(placed.style.outline.map(|o| o.width_px), Some(5));
    Ok(())
}

#[test]
fn a_named_field_wins_over_the_preset() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let mut style = bare_style();
    style["bold"] = json!(false);
    style["color"] = json!("#ff0000ff");
    let more = json!({ "preset": "youtube_title", "style": style });
    let response = edit(&mut editor, create_on(&track, FREE, &more))?;
    let placed = created(&editor, &response)?;
    assert!(!placed.style.finish.bold);
    assert_eq!(
        placed.style.color,
        Rgba {
            r: 0xff,
            g: 0,
            b: 0,
            a: 0xff
        }
    );
    assert!(
        placed.style.finish.shadow.is_some(),
        "l'ombre du modèle reste"
    );
    Ok(())
}

#[test]
fn a_background_without_padding_gets_a_third_of_the_size_around_it() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let mut style = bare_style();
    style["background"] = json!("#000000b3");
    let more = json!({ "style": style });
    let response = edit(&mut editor, create_on(&track, FREE, &more))?;
    let placed = created(&editor, &response)?;
    // 0,35 × 80.
    assert_eq!(placed.style.finish.box_padding_px, 28);
    Ok(())
}

#[test]
fn a_preset_applied_after_a_background_keeps_that_background() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let mut style = bare_style();
    style["background"] = json!("#ffd400ff");
    let response = edit(
        &mut editor,
        create_on(&track, FREE, &json!({ "style": style })),
    )?;
    let placed = created(&editor, &response)?;
    let arguments = json!({ "op": "update", "layer_id": written(placed.id)?, "preset": "episode" });
    edit(&mut editor, arguments)?;
    let after = layer(&editor, placed.id)?;
    assert_eq!(after.style.background, placed.style.background);
    assert_eq!(
        after.style.outline, None,
        "un fond coupe le contour du modèle"
    );
    assert_eq!(after.style.finish.shadow, None, "et son ombre");
    Ok(())
}

#[test]
fn an_update_of_the_shadow_alone_keeps_everything_else() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let shadow = json!({ "color": "#00000080", "offset_x_px": 3, "offset_y_px": -2 });
    let arguments = json!({ "op": "update", "layer_id": written(before.id)?,
        "style": { "shadow": shadow } });
    edit(&mut editor, arguments)?;
    let mut expected = before.clone();
    expected.style.finish.shadow = Some(Shadow {
        color: Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0x80,
        },
        offset_x_px: 3,
        offset_y_px: -2,
        blur_px: 0,
    });
    assert_eq!(layer(&editor, before.id)?, expected);
    let removed = json!({ "op": "update", "layer_id": written(before.id)?,
        "style": { "shadow": "none" } });
    edit(&mut editor, removed)?;
    assert_eq!(
        layer(&editor, before.id)?,
        before,
        "« none » retire l'ombre"
    );
    Ok(())
}

#[test]
fn an_update_with_a_preset_keeps_the_font_the_size_and_the_text() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let arguments = json!({ "op": "update", "layer_id": written(before.id)?, "preset": "neon" });
    let response = edit(&mut editor, arguments)?;
    assert_eq!(response["history_position"], json!(1), "{response}");
    let after = layer(&editor, before.id)?;
    assert_eq!(after.style, TextPreset::Neon.apply(&before.style));
    assert_eq!(
        (after.content(), after.range),
        (before.content(), before.range)
    );
    Ok(())
}

#[test]
fn the_lower_third_placement_places_its_anchor_and_its_position() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, "Titre")?;
    let arguments = json!({ "op": "update", "layer_id": written(before.id)?,
        "placement": "lower_third" });
    edit(&mut editor, arguments)?;
    let after = layer(&editor, before.id)?;
    let (anchor, position) = Placement::LowerThird.place();
    assert_eq!((after.anchor, after.position()), (anchor, position));
    assert_eq!(after.anchor, Anchor::Center);
    Ok(())
}

#[test]
fn a_placement_with_an_anchor_or_a_position_is_refused() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let with_anchor = json!({ "placement": "top", "anchor": "center" });
    let refusal = refused(&mut editor, create_on(&track, FREE, &with_anchor))?;
    assert_eq!(refusal.code, "exclusive_params", "{refusal:?}");
    let title = layer_saying(&editor, "Titre")?;
    let with_position = json!({ "op": "update", "layer_id": written(title.id)?,
        "placement": "bottom", "position": { "x": "1/2", "y": "1/2" } });
    let refusal = refused(&mut editor, with_position)?;
    assert_eq!(refusal.code, "exclusive_params", "{refusal:?}");
    Ok(())
}

/// Le bandeau des épisodes (SV-427) : un fond arrondi, son contour, posés
/// par `create` ; `update` retire le contour et garde le rayon.
#[test]
fn a_rounded_outlined_box_is_placed_then_its_outline_removed() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let mut style = bare_style();
    style["background"] = json!("#ffd400ff");
    style["box_padding_px"] = json!(40);
    style["box_radius_px"] = json!(28);
    style["box_outline"] = json!({ "color": "#000000ff", "width_px": 7 });
    let response = edit(
        &mut editor,
        create_on(&track, FREE, &json!({ "style": style })),
    )?;
    let placed = created(&editor, &response)?;
    assert_eq!(placed.style.finish.box_radius_px, 28);
    assert_eq!(placed.style.finish.box_outline.map(|o| o.width_px), Some(7));
    let id = written(placed.id)?;
    let bare = json!({ "op": "update", "layer_id": id, "style": { "box_outline": "none" } });
    edit(&mut editor, bare)?;
    let kept = layer(&editor, placed.id)?;
    assert_eq!(kept.style.finish.box_outline, None);
    assert_eq!(kept.style.finish.box_radius_px, 28);
    Ok(())
}

/// Une couleur illisible du contour du fond est nommée comme telle.
#[test]
fn an_unreadable_box_outline_colour_names_its_parameter() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let mut style = bare_style();
    style["box_outline"] = json!({ "color": "noir", "width_px": 7 });
    let refusal = refused(
        &mut editor,
        create_on(&track, FREE, &json!({ "style": style })),
    )?;
    assert_eq!(refusal.code, "invalid_color");
    let details = format!("{refusal:?}");
    assert!(details.contains("style.box_outline.color"), "{details}");
    Ok(())
}
