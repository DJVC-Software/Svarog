//! Le solo et le panoramique par `set_track` et `set_clip` (SV-413) :
//! écrits, relus par la page, défaits sous leur nom, et refusés hors
//! bornes.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{EditKind, Editor};

use super::{TestResult, cut, edit, editing, first_clip, first_track, page, refusal};

/// Le solo et le panoramique de la première piste, puis celui de son
/// premier clip, tels que la page les rend.
fn mix(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    let page = page(editor)?;
    Ok(json!([
        page["tracks"][0]["solo"],
        page["tracks"][0]["pan"],
        page["clips"][0]["pan"],
    ]))
}

/// Tue : un réglage écrit dans un autre, ignoré, ou défait sous un autre
/// nom que celui de l'appel.
#[test]
fn solo_and_pans_are_written_read_back_and_undone() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    assert_eq!(mix(&editor)?, json!([false, 0, 0]));
    for arguments in [
        json!({ "op": "set_track", "track_id": track, "solo": true }),
        json!({ "op": "set_track", "track_id": track, "pan": -40 }),
        json!({ "op": "set_clip", "clip_id": clip, "pan": 100 }),
    ] {
        edit(&mut editor, &catalog, arguments)?;
    }
    assert_eq!(mix(&editor)?, json!([true, -40, 100]));
    assert_eq!(editor.undo()?, EditKind::SetSound);
    assert_eq!(editor.undo()?, EditKind::SetPan);
    assert_eq!(editor.undo()?, EditKind::SetSolo);
    assert_eq!(mix(&editor)?, json!([false, 0, 0]));
    Ok(())
}

/// Tue : un panoramique pris tel quel au-delà de ses bornes.
#[test]
fn a_pan_beyond_its_bounds_is_refused_naming_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    for arguments in [
        json!({ "op": "set_track", "track_id": track, "pan": 101 }),
        json!({ "op": "set_clip", "clip_id": clip, "pan": -150 }),
    ] {
        let refused = refusal(&mut editor, &catalog, arguments.clone())?;
        assert_eq!(refused.code, "invalid_params", "{arguments}");
        let named = refused
            .details
            .as_ref()
            .map(|details| &details["parameter"]);
        assert_eq!(named, Some(&json!("pan")), "{arguments}");
    }
    assert_eq!(mix(&editor)?, json!([false, 0, 0]));
    Ok(())
}
