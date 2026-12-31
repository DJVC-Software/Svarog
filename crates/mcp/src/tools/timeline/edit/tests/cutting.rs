//! L'incrustation et le masque d'un clip par `set_clip { key }` et
//! `set_clip { mask }` (SV-447) : chacun un pas, relu par la page sous son
//! nom, retiré par `null`, et jamais nommé avec un autre réglage.

use serde_json::json;
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// Tue : une incrustation sans ses réglages par défaut, relue sous
/// `effects`, écrite en deux pas, ou que `null` ne retirerait pas.
#[test]
fn a_key_is_one_step_read_under_its_name_and_null_removes_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let rank = editor.history_position();
    let keyed = json!({ "op": "set_clip", "clip_id": clip,
        "key": { "color": "#00FF00", "tolerance": 45 } });
    edit(&mut editor, &catalog, keyed)?;
    assert_eq!(editor.history_position(), rank + 1);
    let read = page(&editor)?["clips"][0].clone();
    let expected = json!({ "color": "#00ff00", "tolerance": 45, "softness": 10, "spill": 50 });
    assert_eq!(read["key"], expected, "{read}");
    assert!(read.get("effects").is_none(), "{read}");
    let removed = json!({ "op": "set_clip", "clip_id": clip, "key": null });
    edit(&mut editor, &catalog, removed)?;
    assert!(page(&editor)?["clips"][0].get("key").is_none());
    assert_eq!(editor.undo()?, EditKind::SetVideoEffects);
    assert_eq!(page(&editor)?["clips"][0]["key"], expected);
    Ok(())
}

/// Tue : un masque qui oublierait ses membres absents, une image clé sans
/// affichage, ou une incrustation effacée par le masque.
#[test]
fn a_mask_keeps_its_absent_members_and_the_key() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let keyed = json!({ "op": "set_clip", "clip_id": clip, "key": { "color": "#0000ff" } });
    edit(&mut editor, &catalog, keyed)?;
    let moving = json!({ "keys": [{ "at": "0", "value": 20 }, { "at": "1", "value": 80 }] });
    let masked = json!({ "op": "set_clip", "clip_id": clip,
        "mask": { "shape": "ellipse", "x": moving, "width": 30 } });
    edit(&mut editor, &catalog, masked)?;
    let inverted = json!({ "op": "set_clip", "clip_id": clip,
        "mask": { "shape": "ellipse", "invert": true } });
    edit(&mut editor, &catalog, inverted)?;
    let read = page(&editor)?["clips"][0].clone();
    let mask = &read["mask"];
    assert_eq!(mask["width"], json!(30), "{read}");
    assert_eq!(mask["invert"], json!(true));
    assert_eq!(mask["x"]["keys"][1]["at_display"], json!("00:00:01.000"));
    assert_eq!(read["key"]["color"], json!("#0000ff"));
    Ok(())
}

/// Tue : deux réglages d'un appel écrits en deux pas, une couleur mal
/// écrite prise telle quelle, ou un masque sans forme accepté.
#[test]
fn the_boundary_refuses_two_settings_a_bad_color_and_a_shapeless_mask() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let both = json!({ "op": "set_clip", "clip_id": clip,
        "key": { "color": "#00ff00" }, "mask": { "shape": "rectangle" } });
    assert_eq!(
        refusal(&mut editor, &catalog, both)?.code,
        "exclusive_params"
    );
    let alpha = json!({ "op": "set_clip", "clip_id": clip, "key": { "color": "#00ff00ff" } });
    let refused = refusal(&mut editor, &catalog, alpha)?;
    assert_eq!(refused.code, "invalid_params");
    let parameter = refused.details.map(|details| details["parameter"].clone());
    assert_eq!(parameter, Some(json!("key.color")));
    let shapeless = json!({ "op": "set_clip", "clip_id": clip, "mask": { "width": 40 } });
    assert!(serde_json::from_value::<super::super::params::EditParams>(shapeless).is_err());
    assert!(page(&editor)?["clips"][0].get("key").is_none());
    Ok(())
}
