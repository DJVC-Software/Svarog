//! Retirer et ajouter : `ripple_delete`, `lift`, `extract`, `add_track`,
//! `remove_track` — et le rang que l'historique rend après chacune.

use serde_json::json;
use svarog_timeline::Timecode;

use super::{TestResult, clips, cut, duration, edit, editing, first_clip, first_track};

#[test]
fn ripple_delete_removes_a_clip_and_pulls_what_followed() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "ripple_delete",
            "track_id": track.to_string(),
            "clip_id": clip.to_string(),
        }),
    )?;
    // Les 2 s du premier clip sont parties, le second commence en zéro.
    assert_eq!(response["duration"], json!("3/1"), "{response}");
    assert_eq!(clips(&editor).len(), 1);
    assert_eq!(clips(&editor)[0].0, Timecode::new(0, 1)?);
    Ok(())
}

#[test]
fn lift_empties_an_interval_and_leaves_the_hole() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "lift",
            "track_id": track.to_string(),
            "range": { "start": "0/1", "duration": "1/1" },
        }),
    )?;
    // Le trou reste : rien n'a reculé, et la timeline garde sa durée.
    assert_eq!(response["duration"], json!("5/1"), "{response}");
    assert_eq!(clips(&editor)[0].0, Timecode::new(1, 1)?);
    Ok(())
}

#[test]
fn extract_empties_an_interval_and_closes_the_hole() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "extract", "range": { "start": "0/1", "duration": "1/1" } }),
    )?;
    // Le trou est refermé : tout a avancé d'une seconde.
    assert_eq!(response["duration"], json!("4/1"), "{response}");
    assert_eq!(clips(&editor)[0].0, Timecode::new(0, 1)?);
    Ok(())
}

#[test]
fn add_track_names_the_track_it_created() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let before = editor.timeline().tracks().len();
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "add_track", "kind": "audio", "name": "A1" }),
    )?;
    let tracks = response["created_track_ids"]
        .as_array()
        .map(Vec::len)
        .unwrap_or_default();
    assert_eq!(tracks, 1, "{response}");
    assert_eq!(response["created_clip_ids"], json!([]));
    assert_eq!(editor.timeline().tracks().len(), before + 1);
    Ok(())
}

#[test]
fn remove_track_takes_the_track_and_what_it_carried() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "remove_track", "track_id": track.to_string() }),
    )?;
    assert_eq!(editor.timeline().tracks().len(), 0);
    assert_eq!(response["duration"], json!("0/1"), "{response}");
    assert_eq!(response["history_position"], json!(1));
    Ok(())
}

#[test]
fn the_history_rank_counts_what_can_still_be_undone() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let first = edit(
        &mut editor,
        &catalog,
        json!({ "op": "add_track", "kind": "audio", "name": "A1" }),
    )?;
    let second = edit(
        &mut editor,
        &catalog,
        json!({ "op": "split", "track_id": track.to_string(), "at": "1/1" }),
    )?;
    assert_eq!(first["history_position"], json!(1), "{first}");
    assert_eq!(second["history_position"], json!(2), "{second}");
    editor.undo()?;
    let third = edit(
        &mut editor,
        &catalog,
        json!({ "op": "add_track", "kind": "text", "name": "T1" }),
    )?;
    // Défaire recule le rang, et l'opération suivante repart de là.
    assert_eq!(third["history_position"], json!(2), "{third}");
    assert_eq!(duration(&editor)?, "5/1");
    Ok(())
}
