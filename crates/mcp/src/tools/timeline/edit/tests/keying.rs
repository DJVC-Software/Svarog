//! Une transformation animée par des images clés (SV-422) : écrite par
//! `set_clip` en un pas, relue par la page avec l'instant en deux
//! écritures, rendue fixe par un entier, et ce que la frontière refuse.

use serde_json::json;
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// Tue : des images clés relues fixes, un `at_display` oublié, une
/// courbe écrite en plusieurs pas ou un entier qui garderait la courbe.
#[test]
fn keys_are_written_in_one_step_and_read_back_with_their_display() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let rank = editor.history_position();
    let keyed = json!({ "op": "set_clip", "clip_id": clip, "transform": { "opacity": { "keys": [
        { "at": "0/1", "value": 0 },
        { "at": "00:00:01.500", "value": 100, "ease": "ease" }
    ] } } });
    edit(&mut editor, &catalog, keyed)?;
    assert_eq!(editor.history_position(), rank + 1);
    let written = page(&editor)?["clips"][0]["transform"]["opacity"].clone();
    assert_eq!(
        written,
        json!({ "keys": [
            { "at": "0/1", "at_display": "00:00:00.000", "value": 0, "ease": "linear" },
            { "at": "3/2", "at_display": "00:00:01.500", "value": 100, "ease": "ease" }
        ] })
    );
    let fixed = json!({ "op": "set_clip", "clip_id": clip, "transform": { "opacity": 40 } });
    edit(&mut editor, &catalog, fixed)?;
    assert_eq!(
        page(&editor)?["clips"][0]["transform"]["opacity"],
        json!(40)
    );
    assert_eq!(editor.undo()?, EditKind::SetTransform);
    assert_eq!(page(&editor)?["clips"][0]["transform"]["opacity"], written);
    Ok(())
}

/// Tue : une liste vide prise pour une valeur, deux images clés au même
/// instant, une valeur animée hors bornes, ou un instant décimal.
#[test]
fn the_boundary_refuses_empty_twin_unbounded_and_badly_timed_keys() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let key = |at: &str, value: i32| json!({ "at": at, "value": value });
    let cases = [
        (json!({ "keys": [] }), "invalid_params"),
        (
            json!({ "keys": [key("1/1", 10), key("1/1", 20)] }),
            "invalid_params",
        ),
        (
            json!({ "keys": [key("0/1", 10), key("1/1", 101)] }),
            "invalid_params",
        ),
        (json!({ "keys": [key("1,5", 10)] }), "invalid_time"),
    ];
    for (opacity, code) in cases {
        let arguments =
            json!({ "op": "set_clip", "clip_id": clip, "transform": { "opacity": opacity } });
        let refused = refusal(&mut editor, &catalog, arguments.clone())?;
        assert_eq!(refused.code, code, "{arguments}");
    }
    assert!(page(&editor)?["clips"][0].get("transform").is_none());
    Ok(())
}
