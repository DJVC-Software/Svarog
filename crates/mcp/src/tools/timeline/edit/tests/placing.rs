//! Poser et couper : `insert`, `overwrite`, `split`, `trim`.
//!
//! Chaque test part de `simple_cut` — deux clips bout à bout sur « V1 »,
//! 2 s puis 3 s — et affirme ce que la timeline en garde, pas seulement que
//! l'appel a abouti.

use serde_json::json;
use svarog_timeline::Timecode;

use super::{TestResult, clips, created, cut, edit, editing, first_clip, first_media, first_track};

#[test]
fn insert_places_a_clip_and_pushes_what_follows() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "insert",
            "track_id": track.to_string(),
            "at": "0/1",
            "source": { "media_id": media, "start": "0/1", "duration": "1/1" },
        }),
    )?;
    assert_eq!(created(&response).len(), 1, "{response}");
    assert_eq!(response["duration"], json!("6/1"), "{response}");
    assert_eq!(response["duration_display"], json!("00:00:06.000"));
    assert_eq!(response["history_position"], json!(1));
    assert_eq!(response["created_track_ids"], json!([]));
    Ok(())
}

/// Où se retrouve le clip d'une seconde piste après une insertion en zéro
/// sur la première, `ripple_all_tracks` valant `asked` — absent, faux ou
/// vrai.
fn other_track_after_insert(asked: Option<bool>) -> Result<Timecode, Box<dyn std::error::Error>> {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let video = serde_json::to_value(first_track(&editor)?)?;
    let added = edit(
        &mut editor,
        &catalog,
        json!({ "op": "add_track", "kind": "video", "name": "V2" }),
    )?;
    let other = added["created_track_ids"][0]
        .as_str()
        .ok_or("piste créée absente")?
        .to_owned();
    let source = json!({ "media_id": media, "start": "0/1", "duration": "1/1" });
    edit(
        &mut editor,
        &catalog,
        json!({ "op": "overwrite", "track_id": other, "at": "0/1", "source": source }),
    )?;
    let mut arguments = json!({
        "op": "insert",
        "track_id": video.to_string(),
        "at": "0/1",
        "source": { "media_id": media, "start": "0/1", "duration": "1/1" },
    });
    if let Some(asked) = asked {
        arguments["ripple_all_tracks"] = json!(asked);
    }
    edit(&mut editor, &catalog, arguments)?;
    Ok(editor
        .timeline()
        .tracks()
        .iter()
        .find(|track| track.name == "V2")
        .ok_or("seconde piste perdue")?
        .clips()
        .values()
        .next()
        .ok_or("seconde piste vidée")?
        .position)
}

#[test]
fn an_insertion_moves_only_its_own_track_unless_it_asks_for_the_others() -> TestResult {
    for (asked, expected) in [(None, 0), (Some(false), 0), (Some(true), 1)] {
        assert_eq!(
            other_track_after_insert(asked)?,
            Timecode::new(expected, 1)?,
            "ripple_all_tracks = {asked:?}"
        );
    }
    Ok(())
}

#[test]
fn overwrite_places_a_clip_over_what_was_there_without_moving_the_rest() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "overwrite",
            "track_id": track.to_string(),
            "at": "0/1",
            "source": { "media_id": media, "start": "0/1", "duration": "1/1" },
        }),
    )?;
    assert_eq!(created(&response).len(), 1, "{response}");
    // Rien n'a reculé : le recouvrement rogne, il ne décale pas.
    assert_eq!(response["duration"], json!("5/1"), "{response}");
    assert_eq!(response["history_position"], json!(1));
    Ok(())
}

#[test]
fn split_cuts_one_clip_into_two_and_names_both_halves() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let before = clips(&editor).len();
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "split", "track_id": track.to_string(), "at": "1/1" }),
    )?;
    let halves = created(&response);
    assert_eq!(halves.len(), 2, "{response}");
    assert_ne!(halves[0], halves[1], "{response}");
    assert_eq!(clips(&editor).len(), before + 1);
    assert_eq!(response["duration"], json!("5/1"), "{response}");
    Ok(())
}

#[test]
fn trim_moves_one_edge_and_ripples_what_follows() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "trim",
            "clip_id": clip.to_string(),
            "edge": "out",
            "delta": "1/1",
            "mode": "ripple",
        }),
    )?;
    // Le premier clip gagne une seconde et pousse le second : 6 s.
    assert_eq!(response["duration"], json!("6/1"), "{response}");
    assert_eq!(created(&response), Vec::<String>::new(), "{response}");
    assert_eq!(clips(&editor)[1].0, Timecode::new(3, 1)?);
    Ok(())
}
