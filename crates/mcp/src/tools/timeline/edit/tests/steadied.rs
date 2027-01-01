//! La stabilisation d'un clip par `set_clip { stabilization }` (SV-522) :
//! chaque membre absent gardé, un pas par appel, relue par la page sous
//! son nom, et la frontière qui refuse l'annulation mêlée à un réglage,
//! l'objet vide et la force hors bornes.

use serde_json::json;
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// Tue : un membre absent remis à sa valeur de départ, un réglage écrit
/// en deux pas, ou une stabilisation que la page tairait.
#[test]
fn a_stabilization_keeps_its_absent_members_in_one_step() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let on = json!({ "op": "set_clip", "clip_id": clip,
        "stabilization": { "enabled": true, "shakiness": 8 } });
    edit(&mut editor, &catalog, on)?;
    let rank = editor.history_position();
    let smoother = json!({ "op": "set_clip", "clip_id": clip,
        "stabilization": { "smoothing": 30, "edges": "keep" } });
    edit(&mut editor, &catalog, smoother)?;
    assert_eq!(editor.history_position(), rank + 1);
    let read = page(&editor)?["clips"][0]["stabilization"].clone();
    let expected = json!({ "enabled": true, "shakiness": 8, "smoothing": 30,
        "edges": "keep", "zoom": true });
    assert_eq!(read, expected);
    assert_eq!(editor.undo()?, EditKind::SetStabilization);
    assert_eq!(
        page(&editor)?["clips"][0]["stabilization"]["smoothing"],
        json!(15)
    );
    Ok(())
}

/// Tue : une annulation qui écrirait le réglage qu'elle porte, un objet
/// vide pris pour un pas, ou une force de 11 acceptée.
#[test]
fn the_boundary_refuses_a_mixed_cancel_an_empty_object_and_a_force_beyond_ten() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let mixed = json!({ "op": "set_clip", "clip_id": clip,
        "stabilization": { "cancel": true, "enabled": true } });
    assert_eq!(
        refusal(&mut editor, &catalog, mixed)?.code,
        "exclusive_params"
    );
    let empty = json!({ "op": "set_clip", "clip_id": clip, "stabilization": {} });
    assert_eq!(refusal(&mut editor, &catalog, empty)?.code, "empty_update");
    let shaken = json!({ "op": "set_clip", "clip_id": clip,
        "stabilization": { "shakiness": 11 } });
    let refused = refusal(&mut editor, &catalog, shaken)?;
    assert_eq!(refused.code, "invalid_params");
    let parameter = refused.details.map(|details| details["parameter"].clone());
    assert_eq!(parameter, Some(json!("stabilization.shakiness")));
    assert!(page(&editor)?["clips"][0].get("stabilization").is_none());
    Ok(())
}
