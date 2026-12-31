//! `create` : ce qu'il pose, ce qu'il rend, et les défauts qu'il publie.

use serde_json::json;
use svarog_timeline::{
    Align, Anchor, Outline, Ratio, Rgba, TextStyle, TimeRange, Timecode, TrackKind,
};

use super::{TestResult, create_on, created, edit, editing, track_of, written};

/// Après les clips, où la piste « Titres » est libre : `[5, 6)`.
const FREE: &str = "5/1";

/// Une couleur écrite canal par canal, sans passer par la lecture de
/// `#rrggbbaa` que l'outil emprunte.
const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    Rgba { r, g, b, a }
}

#[test]
fn create_places_the_layer_it_describes_and_returns_its_identifier() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let arguments = create_on(
        &track,
        FREE,
        &json!({ "style": {
            "font_family": "Arial",
            "size_px": 64,
            "color": "#ffcc00ff",
            "align": "left",
        }}),
    );
    let response = edit(&mut editor, arguments)?;
    // Le calque finit en 6 s, au-delà des clips : la durée le suit.
    assert_eq!(response["duration"], json!("6/1"), "{response}");
    assert_eq!(response["history_position"], json!(1), "{response}");

    let placed = created(&editor, &response)?;
    assert_eq!(placed.content(), "Fin");
    assert_eq!(
        placed.range,
        TimeRange::new(Timecode::new(5, 1)?, Timecode::new(1, 1)?)?
    );
    let expected = TextStyle {
        font_family: "Arial".to_owned(),
        size_px: 64,
        color: rgba(0xff, 0xcc, 0x00, 0xff),
        outline: None,
        background: None,
        align: Align::Left,
        finish: svarog_timeline::Finish::default(),
    };
    assert_eq!(placed.style, expected);
    Ok(())
}

/// Les deux défauts que la description publie : `center`, et le centre de
/// l'image.
#[test]
fn create_without_anchor_nor_position_centres_the_layer_in_the_image() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let response = edit(&mut editor, create_on(&track, FREE, &json!({})))?;
    let placed = created(&editor, &response)?;
    assert_eq!(placed.anchor, Anchor::Center);
    assert_eq!(placed.position(), (Ratio::new(1, 2)?, Ratio::new(1, 2)?));
    Ok(())
}

#[test]
fn create_places_the_anchor_position_outline_and_background_it_names() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let arguments = create_on(
        &track,
        FREE,
        &json!({
            "anchor": "bottom_center",
            "position": { "x": "1/2", "y": "9/10" },
            "style": {
                "font_family": "DejaVu Sans",
                "size_px": 48,
                "color": "#ffffffff",
                "outline": { "color": "#000000ff", "width_px": 3 },
                "background": "#00000080",
                "align": "center",
            },
        }),
    );
    let response = edit(&mut editor, arguments)?;
    let placed = created(&editor, &response)?;
    assert_eq!(placed.anchor, Anchor::BottomCenter);
    assert_eq!(placed.position(), (Ratio::new(1, 2)?, Ratio::new(9, 10)?));
    let outline = Outline {
        color: rgba(0, 0, 0, 0xff),
        width_px: 3,
    };
    assert_eq!(placed.style.outline, Some(outline));
    assert_eq!(placed.style.background, Some(rgba(0, 0, 0, 0x80)));
    Ok(())
}

/// `"none"` se lit en `create` comme en `update` : une seule grammaire.
#[test]
fn create_reads_none_as_no_outline_and_no_background() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let arguments = create_on(
        &track,
        FREE,
        &json!({ "style": {
            "font_family": "DejaVu Sans",
            "size_px": 48,
            "color": "#ffffffff",
            "outline": "none",
            "background": "none",
            "align": "right",
        }}),
    );
    let response = edit(&mut editor, arguments)?;
    let placed = created(&editor, &response)?;
    assert_eq!(
        (placed.style.outline, placed.style.background),
        (None, None)
    );
    assert_eq!(placed.style.align, Align::Right);
    Ok(())
}

/// La piste désignée par son nom (SV-430) reçoit le calque comme par son
/// identifiant.
#[test]
fn create_on_a_track_named_places_the_layer_there() -> TestResult {
    let mut editor = editing()?;
    let mut arguments = create_on("", FREE, &json!({}));
    if let Some(fields) = arguments.as_object_mut() {
        fields.remove("track_id");
        fields.insert("track".to_owned(), json!("Titres"));
    }
    let response = edit(&mut editor, arguments)?;
    let placed = created(&editor, &response)?;
    let titles = track_of(&editor, TrackKind::Text)?;
    let on = editor
        .timeline()
        .layer(placed.id)
        .map(|(track, _)| track.id());
    assert_eq!(on, Some(titles));
    Ok(())
}
