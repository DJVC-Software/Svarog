//! `update` et `delete` : ce qu'ils touchent, et surtout ce qu'ils ne
//! touchent pas.
//!
//! Le calque changé se compare **entier** à celui d'avant, où seuls les
//! champs nommés ont été posés à la main : un champ que l'outil écraserait
//! sans qu'on le lui demande fait tomber l'égalité.

use serde_json::json;
use svarog_timeline::{Align, Anchor, Outline, Ratio, Rgba, TimeRange, Timecode};

use super::{TestResult, edit, editing, layer, layer_saying, layers, written};

/// Le tiers inférieur de la fixture : contour noir de 2 px, sans fond,
/// ancré en bas au centre, en `[2, 5)`.
const LOWER_THIRD: &str = "Tiers inférieur";

#[test]
fn a_partial_style_changes_the_field_it_names_and_no_other() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let title = layer_saying(&editor, "Titre")?;
    let response = edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "style": { "color": "#ff0000ff" },
        }),
    )?;
    assert_eq!(response["created_layer_ids"], json!([]), "{response}");
    assert_eq!(response["history_position"], json!(1), "{response}");

    let mut expected = before.clone();
    expected.style.color = Rgba {
        r: 0xff,
        g: 0,
        b: 0,
        a: 0xff,
    };
    assert_eq!(layer(&editor, before.id)?, expected);
    assert_eq!(layer(&editor, title.id)?, title, "l'autre calque a bougé");
    Ok(())
}

/// La police seule : un changement à elle seule, ni refusée comme un
/// `update` vide, ni perdue en route.
#[test]
fn a_font_family_alone_changes_the_font_and_nothing_else() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let response = edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "style": { "font_family": "Arial" },
        }),
    )?;
    assert_eq!(response["history_position"], json!(1), "{response}");
    let mut expected = before.clone();
    expected.style.font_family = "Arial".to_owned();
    assert_eq!(layer(&editor, before.id)?, expected);
    Ok(())
}

/// Le contour seul, retiré puis reposé : chacun est un changement à lui
/// seul, sans fond ni autre champ pour le porter.
#[test]
fn an_outline_alone_is_removed_then_drawn_again() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let id = written(before.id)?;
    let removed = json!({ "op": "update", "layer_id": id, "style": { "outline": "none" } });
    edit(&mut editor, removed)?;
    let mut expected = before.clone();
    expected.style.outline = None;
    assert_eq!(layer(&editor, before.id)?, expected);

    let red = json!({ "color": "#ff0000ff", "width_px": 4 });
    let drawn = json!({ "op": "update", "layer_id": id, "style": { "outline": red } });
    let response = edit(&mut editor, drawn)?;
    assert_eq!(response["history_position"], json!(2), "{response}");
    expected.style.outline = Some(Outline {
        color: Rgba {
            r: 0xff,
            g: 0,
            b: 0,
            a: 0xff,
        },
        width_px: 4,
    });
    assert_eq!(layer(&editor, before.id)?, expected);
    Ok(())
}

#[test]
fn update_moves_the_range_and_replaces_the_content_and_nothing_else() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let response = edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "range": { "start": "5/1", "duration": "2/1" },
            "content": "Sous-titre",
        }),
    )?;
    // Le calque finit désormais en 7 s, au-delà des clips.
    assert_eq!(response["duration"], json!("7/1"), "{response}");
    let mut expected = before.clone();
    expected.range = TimeRange::new(Timecode::new(5, 1)?, Timecode::new(2, 1)?)?;
    expected.set_content("Sous-titre")?;
    assert_eq!(layer(&editor, before.id)?, expected);
    Ok(())
}

#[test]
fn update_places_the_anchor_and_the_position_it_names() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "anchor": "top_left",
            "position": { "x": "0/1", "y": "1/10" },
        }),
    )?;
    let after = layer(&editor, before.id)?;
    assert_eq!(after.anchor, Anchor::TopLeft);
    assert_eq!(after.position(), (Ratio::new(0, 1)?, Ratio::new(1, 10)?));
    assert_eq!(
        (&after.style, after.content()),
        (&before.style, LOWER_THIRD)
    );
    Ok(())
}

/// L'écriture explicite que l'ADR impose, `null` valant l'absence : un fond
/// posé puis retiré, et le contour de la fixture retiré, par `"none"`.
#[test]
fn none_removes_the_outline_and_the_background() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let id = written(before.id)?;
    edit(
        &mut editor,
        json!({ "op": "update", "layer_id": id, "style": { "background": "#000000cc" } }),
    )?;
    let backed = layer(&editor, before.id)?;
    assert!(backed.style.background.is_some(), "le fond n'est pas posé");
    assert!(
        before.style.outline.is_some(),
        "la fixture a perdu son contour"
    );

    let response = edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": id,
            "style": { "outline": "none", "background": "none" },
        }),
    )?;
    assert_eq!(response["history_position"], json!(2), "{response}");
    let mut expected = before.clone();
    expected.style.outline = None;
    // La marge que le fond a reçue reste, sans fond elle ne dessine rien.
    expected.style.finish.box_padding_px = backed.style.finish.box_padding_px;
    assert_eq!(layer(&editor, before.id)?, expected);
    Ok(())
}

/// `null` n'est pas `"none"` : il vaut l'absence, et le contour reste.
#[test]
fn null_leaves_the_outline_in_place() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "style": { "outline": null, "background": null, "size_px": 60 },
        }),
    )?;
    let mut expected = before.clone();
    expected.style.size_px = 60;
    assert_eq!(layer(&editor, before.id)?, expected);
    Ok(())
}

/// Le domaine compare avant d'écrire : un calque rendu à l'identique
/// n'entre pas à l'historique, et le rang qui ne bouge pas le dit.
#[test]
fn an_update_to_the_values_in_place_writes_no_step() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, LOWER_THIRD)?;
    let response = edit(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "content": LOWER_THIRD,
            "anchor": "bottom_center",
        }),
    )?;
    assert_eq!(response["history_position"], json!(0), "{response}");
    assert_eq!(layer(&editor, before.id)?, before);
    Ok(())
}

/// Chaque membre des deux énumérations de la frontière se lit comme le
/// membre du domaine qui porte son nom : une table croisée par erreur
/// poserait l'ancre ou l'alignement d'à côté, sans refus.
#[test]
fn every_anchor_and_alignment_reads_as_the_domain_member_of_its_name() -> TestResult {
    let mut editor = editing()?;
    let id = layer_saying(&editor, LOWER_THIRD)?.id;
    for (name, anchor) in [
        ("top_left", Anchor::TopLeft),
        ("top_center", Anchor::TopCenter),
        ("top_right", Anchor::TopRight),
        ("center_left", Anchor::CenterLeft),
        ("center", Anchor::Center),
        ("center_right", Anchor::CenterRight),
        ("bottom_left", Anchor::BottomLeft),
        ("bottom_center", Anchor::BottomCenter),
        ("bottom_right", Anchor::BottomRight),
    ] {
        let arguments = json!({ "op": "update", "layer_id": written(id)?, "anchor": name });
        edit(&mut editor, arguments)?;
        assert_eq!(layer(&editor, id)?.anchor, anchor, "{name}");
    }
    for (name, align) in [
        ("left", Align::Left),
        ("center", Align::Center),
        ("right", Align::Right),
    ] {
        let arguments =
            json!({ "op": "update", "layer_id": written(id)?, "style": { "align": name } });
        edit(&mut editor, arguments)?;
        assert_eq!(layer(&editor, id)?.style.align, align, "{name}");
    }
    Ok(())
}

#[test]
fn delete_removes_the_layer_it_names_and_no_other() -> TestResult {
    let mut editor = editing()?;
    let title = layer_saying(&editor, "Titre")?;
    let kept = layer_saying(&editor, LOWER_THIRD)?;
    let response = edit(
        &mut editor,
        json!({ "op": "delete", "layer_id": written(title.id)? }),
    )?;
    assert_eq!(response["created_layer_ids"], json!([]), "{response}");
    assert_eq!(response["history_position"], json!(1), "{response}");
    assert_eq!(layers(&editor), vec![kept]);
    Ok(())
}
