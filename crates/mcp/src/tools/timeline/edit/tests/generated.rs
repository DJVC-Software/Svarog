//! Le marquage synthétique d'une piste par `set_track` (SV-474) : écrit,
//! relu par la page, défait sous le nom `set_track`.

use serde_json::json;
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_track, page};

/// Tue : le champ ignoré, tu par la page, ou défait sous un autre nom.
#[test]
fn a_track_is_marked_synthetic_read_back_and_undone() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    assert_eq!(page(&editor)?["tracks"][0]["synthetic"], json!(false));
    let marked = json!({ "op": "set_track", "track_id": track, "synthetic": true });
    edit(&mut editor, &catalog, marked)?;
    assert_eq!(page(&editor)?["tracks"][0]["synthetic"], json!(true));
    assert_eq!(editor.undo()?, EditKind::SetSynthetic);
    assert_eq!(page(&editor)?["tracks"][0]["synthetic"], json!(false));
    Ok(())
}
