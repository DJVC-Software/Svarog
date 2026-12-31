//! La couleur de l'image d'un clip par `set_clip` (SV-397) : un objet de
//! la forme de `transform`, un pas, ses membres absents gardés, relu par
//! la page, et ce que la frontière en refuse.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{EditKind, Editor};

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// La couleur du premier clip, telle que la page la rend ; la neutre
/// entière si elle se tait.
fn color(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    let written = page(editor)?["clips"][0].get("color").cloned();
    Ok(written.unwrap_or_else(neutral))
}

/// La couleur neutre entière.
fn neutral() -> Value {
    json!({
        "brightness": 0, "contrast": 100, "saturation": 100, "gamma": 100,
        "temperature": 6500
    })
}

/// Tue : un membre absent remis au neutre, la transformation touchée, ou
/// la correction écrite en plusieurs pas, ou nommée d'un autre mot.
#[test]
fn a_color_keeps_its_unnamed_members_and_is_one_step_each_call() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    assert_eq!(color(&editor)?, neutral());
    let rank = editor.history_position();
    let warm = json!({ "op": "set_clip", "clip_id": clip, "color": { "temperature": 4000 } });
    edit(&mut editor, &catalog, warm)?;
    let grey = json!({ "op": "set_clip", "clip_id": clip, "color": { "saturation": 0 } });
    edit(&mut editor, &catalog, grey)?;
    assert_eq!(editor.history_position(), rank + 2);
    let mut after = neutral();
    after["temperature"] = json!(4000);
    after["saturation"] = json!(0);
    assert_eq!(color(&editor)?, after);
    assert!(page(&editor)?["clips"][0].get("transform").is_none());
    assert_eq!(editor.undo()?, EditKind::SetColor);
    assert_eq!(color(&editor)?["saturation"], json!(100));
    assert_eq!(color(&editor)?["temperature"], json!(4000));
    Ok(())
}

/// Tue : une valeur hors bornes prise telle quelle, nommée sans son
/// objet, ou un objet vide qui écrirait un pas pour rien.
#[test]
fn the_boundary_refuses_a_bound_and_an_empty_color() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let beyond = json!({ "op": "set_clip", "clip_id": clip, "color": { "gamma": 5 } });
    let refused = refusal(&mut editor, &catalog, beyond)?;
    assert_eq!(refused.code, "invalid_params");
    let parameter = refused.details.map(|details| details["parameter"].clone());
    assert_eq!(parameter, Some(json!("color.gamma")));
    let empty = json!({ "op": "set_clip", "clip_id": clip, "color": {} });
    assert_eq!(refusal(&mut editor, &catalog, empty)?.code, "empty_update");
    assert_eq!(color(&editor)?, neutral());
    Ok(())
}
