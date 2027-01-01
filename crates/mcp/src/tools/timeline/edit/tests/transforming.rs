//! La transformation de l'image d'un clip par `set_clip` (SV-396) : un
//! objet, un pas, ses membres absents gardés, relue par la page, et ce
//! que la frontière en refuse.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{EditKind, Editor};

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// La transformation du premier clip, telle que la page la rend ; la
/// neutre entière si elle se tait.
fn transform(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    let written = page(editor)?["clips"][0]
        .get("transform")
        .cloned()
        .unwrap_or_else(neutral);
    Ok(written)
}

/// La transformation neutre entière.
fn neutral() -> Value {
    json!({
        "x": 0, "y": 0, "scale": 100, "rotation": 0, "opacity": 100,
        "crop_top": 0, "crop_bottom": 0, "crop_left": 0, "crop_right": 0
    })
}

/// Tue : une page qui écrirait les objets neutres de chaque clip, et
/// dépasserait son budget (`budget.rs`).
#[test]
fn a_neutral_clip_writes_neither_transform_nor_color() -> TestResult {
    let (editor, _) = editing(cut()?)?;
    let clip = &page(&editor)?["clips"][0];
    assert!(
        clip.get("transform").is_none() && clip.get("color").is_none(),
        "{clip}"
    );
    Ok(())
}

/// Deux appels : le second ne nomme que l'opacité, et le décalage du
/// premier reste. Chacun est un pas, défait sous le nom `set_clip`.
///
/// Tue : un membre absent remis au neutre, une transformation écrite en
/// plusieurs pas, ou nommée d'un autre mot.
#[test]
fn a_transform_keeps_its_unnamed_members_and_is_one_step_each_call() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    assert_eq!(transform(&editor)?, neutral());
    let rank = editor.history_position();
    let moved = json!({ "op": "set_clip", "clip_id": clip, "transform": { "x": 40, "y": -30 } });
    edit(&mut editor, &catalog, moved)?;
    let faded = json!({ "op": "set_clip", "clip_id": clip, "transform": { "opacity": 25 } });
    edit(&mut editor, &catalog, faded)?;
    assert_eq!(editor.history_position(), rank + 2);
    let mut after = neutral();
    after["x"] = json!(40);
    after["y"] = json!(-30);
    after["opacity"] = json!(25);
    assert_eq!(transform(&editor)?, after);
    assert_eq!(editor.undo()?, EditKind::SetTransform);
    assert_eq!(transform(&editor)?["opacity"], json!(100));
    assert_eq!(transform(&editor)?["x"], json!(40));
    editor.undo()?;
    assert_eq!(transform(&editor)?, neutral());
    editor.redo()?;
    editor.redo()?;
    assert_eq!(transform(&editor)?, after);
    Ok(())
}

/// Tue : une valeur hors bornes prise telle quelle, un objet vide qui
/// écrirait un pas pour rien, ou la transformation hors de la règle d'un
/// seul champ.
#[test]
fn the_boundary_refuses_a_bound_an_empty_transform_and_two_fields() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let cases = [
        (json!({ "transform": { "scale": 0 } }), "invalid_params"),
        (
            json!({ "transform": { "crop_left": 101 } }),
            "invalid_params",
        ),
        (json!({ "transform": {} }), "empty_update"),
        (
            json!({ "volume": 50, "transform": { "x": 1 } }),
            "exclusive_params",
        ),
    ];
    for (fields, code) in cases {
        let mut arguments = json!({ "op": "set_clip", "clip_id": clip });
        for (name, value) in fields.as_object().into_iter().flatten() {
            arguments[name] = value.clone();
        }
        let refused = refusal(&mut editor, &catalog, arguments.clone())?;
        assert_eq!(refused.code, code, "{arguments}");
    }
    assert_eq!(transform(&editor)?, neutral());
    Ok(())
}

/// Le mode de fusion (SV-521) se règle seul, garde les autres membres,
/// se relit par la page, et revient au normal, qui se tait.
///
/// Tue : un mode ignoré, un mode qui remettrait l'opacité au neutre, un
/// retour au normal impossible, ou un mode inconnu pris tel quel.
#[test]
fn a_blend_mode_is_set_alone_and_back_to_normal() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let faded = json!({ "op": "set_clip", "clip_id": clip, "transform": { "opacity": 60 } });
    edit(&mut editor, &catalog, faded)?;
    let screened = json!({ "op": "set_clip", "clip_id": clip, "transform": { "blend": "screen" } });
    edit(&mut editor, &catalog, screened)?;
    let mut after = neutral();
    after["opacity"] = json!(60);
    after["blend"] = json!("screen");
    assert_eq!(transform(&editor)?, after);
    let normal = json!({ "op": "set_clip", "clip_id": clip, "transform": { "blend": "normal" } });
    edit(&mut editor, &catalog, normal)?;
    assert!(transform(&editor)?.get("blend").is_none());
    let unknown = json!({ "op": "set_clip", "clip_id": clip, "transform": { "blend": "dodge" } });
    assert!(edit(&mut editor, &catalog, unknown).is_err());
    Ok(())
}
