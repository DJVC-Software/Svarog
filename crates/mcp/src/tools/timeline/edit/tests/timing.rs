//! Le temps d'un clip (SV-428) : `set_clip` le lit à l'envers ou le
//! rejoue en rampe, `insert { freeze }` fige une trame, chacun en un pas.

use serde_json::json;
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_clip, first_media, page, refusal};

/// Tue : un sens qui ne s'écrit pas, ne se relit pas, ou ne se défait pas.
#[test]
fn a_reversed_clip_is_read_back_reversed_and_undone_as_set_clip() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let call = json!({ "op": "set_clip", "clip_id": clip, "reverse": true });
    edit(&mut editor, &catalog, call)?;
    assert_eq!(page(&editor)?["clips"][0]["reverse"], json!(true));
    assert_eq!(editor.undo()?, EditKind::SetReverse);
    assert!(page(&editor)?["clips"][0].get("reverse").is_none());
    Ok(())
}

/// Tue : une rampe qui ne rend pas ses morceaux, ou qui pose plus d'un pas.
#[test]
fn a_ramp_returns_its_five_pieces_in_one_step() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let rank = editor.history_position();
    let call = json!({ "op": "set_clip", "clip_id": clip, "ramp": "montage" });
    let done = edit(&mut editor, &catalog, call)?;
    let created = done["created_clip_ids"].as_array().map_or(0, Vec::len);
    assert_eq!(created, 5, "{done}");
    assert_eq!(editor.history_position(), rank + 1);
    assert_eq!(page(&editor)?["clips"][0]["speed"], json!("1/2"));
    assert_eq!(editor.undo()?, EditKind::SetRamp);
    Ok(())
}

/// Tue : une image figée qui ne dure pas ce qu'on demande, qui joue plus
/// d'une trame, ou qui ne recule pas ce qui suit.
#[test]
fn a_frozen_frame_lasts_its_hold_in_seconds_and_pushes_what_follows() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let call = json!({
        "op": "insert", "track": "V1", "at": "2",
        "source": { "media_id": media, "start": "0.4" }, "freeze": "1.2",
    });
    edit(&mut editor, &catalog, call)?;
    let clips = page(&editor)?["clips"].clone();
    let frozen = &clips[1];
    assert_eq!(frozen["freeze"], json!(true), "{frozen}");
    assert_eq!(frozen["duration"], json!("6/5"));
    assert_eq!(frozen["source"]["duration"], json!("1/25"), "une trame");
    assert_eq!(
        clips[2]["position"],
        json!("16/5"),
        "la suite recule de 1,2 s"
    );
    Ok(())
}

/// Tue : une image figée qui accepterait une durée de source à côté.
#[test]
fn a_freeze_with_a_source_duration_is_refused() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let call = json!({
        "op": "insert", "track": "V1", "at": "2", "freeze": "2",
        "source": { "media_id": media, "start": "0", "duration": "1" },
    });
    assert_eq!(
        refusal(&mut editor, &catalog, call)?.code,
        "exclusive_params"
    );
    Ok(())
}
