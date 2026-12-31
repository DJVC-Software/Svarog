//! Les mouvements de caméra d'un clip par `set_clip` (SV-431) : un objet
//! de la forme de `color`, chaque membre nommé remplacé entier, relu par
//! la page avec ses affichages, et ce que la frontière en refuse.

use serde_json::json;
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// Tue : un punch ou un tremblement perdu, un instant en secondes mal lu,
/// un membre absent remis à rien, ou un réglage en plusieurs pas.
#[test]
fn a_motion_is_written_member_by_member_and_read_with_its_displays() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let rank = editor.history_position();
    let motion = json!({
        "punch": [{ "at": "1.5" }, { "at": "1/2", "strength": 30 }],
        "shake": [{ "at": "1/1", "duration": "0.5", "strength": 80 }],
    });
    let moved = json!({ "op": "set_clip", "clip_id": clip, "motion": motion });
    edit(&mut editor, &catalog, moved)?;
    let unpunched = json!({ "op": "set_clip", "clip_id": clip, "motion": { "punch": [] } });
    let read = page(&editor)?["clips"][0]["motion"].clone();
    edit(&mut editor, &catalog, unpunched)?;
    assert_eq!(editor.history_position(), rank + 2);
    assert_eq!(read["punch"][0]["at"], json!("3/2"), "{read}");
    assert_eq!(
        read["punch"][0]["strength"],
        json!(14),
        "la force par défaut"
    );
    assert_eq!(read["punch"][1]["at_display"], json!("00:00:00.500"));
    assert_eq!(read["shake"][0]["duration_display"], json!("00:00:00.500"));
    let after = page(&editor)?["clips"][0]["motion"].clone();
    assert!(after.get("punch").is_none() && after["shake"][0]["strength"] == json!(80));
    assert_eq!(editor.undo()?, EditKind::SetMotion);
    Ok(())
}

/// Tue : une force hors bornes prise telle quelle, un tremblement sans
/// durée, `"bars"` sans musique, ou un objet vide qui écrirait un pas.
#[test]
fn the_boundary_refuses_a_bound_an_empty_shake_and_bars_without_music() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let cases = [
        (
            json!({ "punch": [{ "at": "1", "strength": 0 }] }),
            "invalid_params",
        ),
        (
            json!({ "shake": [{ "at": "1", "duration": "0" }] }),
            "invalid_params",
        ),
        (json!({ "pulse": { "at": "bars" } }), "invalid_params"),
        (json!({}), "empty_update"),
    ];
    for (motion, code) in cases {
        let call = json!({ "op": "set_clip", "clip_id": clip, "motion": motion });
        assert_eq!(refusal(&mut editor, &catalog, call)?.code, code, "{motion}");
    }
    assert!(page(&editor)?["clips"][0].get("motion").is_none());
    Ok(())
}
