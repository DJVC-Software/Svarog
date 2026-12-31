//! Ce que l'outil refuse, et ce que le refus dit à l'agent.
//!
//! Deux frontières : celle des chaînes, qui refuse avant d'atteindre le
//! domaine, et celle du domaine, dont le refus traverse la table des codes
//! (ADR 0007) sans perdre ce qu'il nomme.

use serde_json::json;
use svarog_timeline::Timecode;

use super::{TestResult, cut, edit, editing, first_clip, first_media, first_track, refusal};

#[test]
fn a_clip_moved_onto_an_occupied_place_is_refused_naming_both_clips() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let first = first_clip(&editor)?;
    let track = first_track(&editor)?;
    let second = editor
        .timeline()
        .track(track)
        .ok_or("piste absente")?
        .clips()
        .values()
        .nth(1)
        .ok_or("piste à un seul clip")?
        .id;
    // Le second clip occupe [2, 5) : y poser le premier, qui dure 2 s, le
    // ferait empiéter dessus.
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({
            "op": "move",
            "clip_id": serde_json::to_value(first)?.to_string(),
            "track_id": serde_json::to_value(track)?.to_string(),
            "at": "3/1",
        }),
    )?;
    // Le ticket attend `Overlap`. Mesuré : le domaine juge le voisinage
    // avant de poser, et rend `Collision`, qui nomme les deux mêmes clips
    // — `Overlap` garde `Track::add_clip`, qu'aucune des vingt-trois opérations
    // n'atteint sans passer par ce juge-là.
    assert_eq!(refused.code, "collision", "{refused:?}");
    let details = refused.details.ok_or("refus sans détails")?;
    assert_eq!(
        details["clip"],
        json!(serde_json::to_value(first)?.to_string()),
        "{details}"
    );
    assert_eq!(
        details["with"],
        json!(serde_json::to_value(second)?.to_string()),
        "{details}"
    );
    assert_eq!(
        editor.history_position(),
        0,
        "un refus est entré à l'historique"
    );
    Ok(())
}

#[test]
fn a_cut_between_two_frames_is_refused_naming_the_frame_that_contains_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    // La timeline est à 25 i/s : un tiers de seconde vaut 8,33 trames, et
    // la huitième commence à 8/25 s. C'est cette borne que l'agent
    // reprend ; sans elle, il ne connaît pas la grille (SV-266).
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({ "op": "split", "track_id": track, "at": "1/3" }),
    )?;
    assert_eq!(refused.code, "off_frame", "{refused:?}");
    assert_eq!(
        refused.message,
        "1/3 s hors trame : trame précédente 8/25 s à 25/1 i/s"
    );
    assert_eq!(refused.details, None, "le message dit tout");
    assert_eq!(
        editor.history_position(),
        0,
        "un refus n'entre pas à l'historique"
    );
    Ok(())
}

#[test]
fn a_media_absent_from_the_catalogue_is_refused_with_the_clip_it_would_have_played() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({
            "op": "insert",
            "track_id": track.to_string(),
            "at": "0/1",
            "source": { "media_id": "9999", "start": "0/1", "duration": "1/1" },
        }),
    )?;
    assert_eq!(refused.code, "unknown_media", "{refused:?}");
    let details = refused.details.ok_or("refus sans détails")?;
    assert_eq!(details["media"], json!("9999"), "{details}");
    Ok(())
}

#[test]
fn a_source_longer_than_its_medium_is_refused_before_anything_is_written() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let before = editor.timeline().duration();
    // Les médias du catalogue de test durent une minute.
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({
            "op": "insert",
            "track_id": track.to_string(),
            "at": "0/1",
            "source": { "media_id": media, "start": "0/1", "duration": "61/1" },
        }),
    )?;
    assert_eq!(refused.code, "source_exhausted", "{refused:?}");
    assert_eq!(editor.timeline().duration(), before, "la timeline a changé");
    assert_eq!(
        editor.history_position(),
        0,
        "l'historique a gardé un refus"
    );
    Ok(())
}

#[test]
fn an_unknown_track_is_refused_by_the_same_code_whichever_operation_names_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    for arguments in [
        json!({ "op": "remove_track", "track_id": "9999" }),
        json!({
            "op": "lift",
            "track_id": "9999",
            "range": { "start": "0/1", "duration": "1/1" },
        }),
    ] {
        let named = arguments["op"].clone();
        let refused = refusal(&mut editor, &catalog, arguments)?;
        assert_eq!(refused.code, "unknown_track", "{named} : {refused:?}");
    }
    Ok(())
}

#[test]
fn an_identifier_that_is_not_a_decimal_string_is_refused_at_the_frontier() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    for (arguments, parameter) in [
        (
            json!({ "op": "remove_track", "track_id": "012" }),
            "track_id",
        ),
        (
            json!({ "op": "slip", "clip_id": "-1", "delta": "1/1" }),
            "clip_id",
        ),
    ] {
        let refused = refusal(&mut editor, &catalog, arguments)?;
        assert_eq!(refused.code, "invalid_id", "{refused:?}");
        let details = refused.details.ok_or("refus sans détails")?;
        assert_eq!(details["parameter"], json!(parameter), "{details}");
    }
    Ok(())
}

#[test]
fn a_time_written_as_a_frame_count_or_a_decimal_comma_is_refused_with_its_parameter() -> TestResult
{
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?;
    for written in ["00:00:02:12", "2,5", "2s"] {
        let refused = refusal(
            &mut editor,
            &catalog,
            json!({ "op": "slip", "clip_id": clip.to_string(), "delta": written }),
        )?;
        assert_eq!(refused.code, "invalid_time", "« {written} » : {refused:?}");
        let details = refused.details.ok_or("refus sans détails")?;
        assert_eq!(details["parameter"], json!("delta"), "{details}");
    }
    Ok(())
}

#[test]
fn an_empty_interval_is_refused_by_the_domain_rule_not_by_the_tool() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({ "op": "extract", "range": { "start": "0/1", "duration": "0/1" } }),
    )?;
    assert_eq!(refused.code, "empty_range", "{refused:?}");
    Ok(())
}

#[test]
fn a_zero_shift_changes_nothing_and_does_not_enter_the_history() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?;
    let before = editor.timeline().duration();
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "slip", "clip_id": clip.to_string(), "delta": "0/1" }),
    )?;
    // Le domaine ne garde rien d'un écart nul : le rang le dit.
    assert_eq!(response["history_position"], json!(0), "{response}");
    assert_eq!(editor.timeline().duration(), before);
    assert_eq!(before, Timecode::new(5, 1)?);
    Ok(())
}
