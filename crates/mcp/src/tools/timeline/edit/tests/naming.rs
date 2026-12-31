//! Écrire moins (SV-430) : une piste par son nom, une source sans durée,
//! des secondes décimales.
//!
//! Chaque test part de `simple_cut` — deux clips bout à bout sur « V1 »,
//! 2 s puis 3 s, à 25 i/s — et affirme ce que la timeline en garde.

use serde_json::{Value, json};
use svarog_timeline::{MediaCatalog, MediaRef, TimeRange, Timecode};

use super::{TestResult, clips, cut, edit, editing, first_media, refusal};

/// Le catalogue de test, le média de la fixture long de `duration`.
fn lasting(
    catalog: &mut MediaCatalog,
    media: &str,
    duration: Timecode,
) -> Result<(), Box<dyn std::error::Error>> {
    catalog.insert(MediaRef {
        id: serde_json::from_value(json!(media.parse::<u64>()?))?,
        duration,
        has_video: true,
        audio_channels: 2,
        frame_rate: None,
    });
    Ok(())
}

/// Un `overwrite` sur « V1 » en 10 s, la source `source`.
fn overwrite_on_v1(source: &Value) -> Value {
    json!({ "op": "overwrite", "track": "V1", "at": "10", "source": source })
}

/// La source du dernier clip de « V1 ».
fn last_source(editor: &svarog_timeline::Editor) -> Result<TimeRange, Box<dyn std::error::Error>> {
    Ok(clips(editor).last().ok_or("aucun clip")?.1)
}

#[test]
fn a_track_named_in_place_of_its_identifier_receives_the_clip() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "1/1" });
    let response = edit(&mut editor, &catalog, overwrite_on_v1(&source))?;
    assert_eq!(response["duration"], json!("11/1"), "{response}");
    assert_eq!(clips(&editor).len(), 3);
    Ok(())
}

#[test]
fn a_source_without_duration_plays_the_whole_media_down_to_a_frame() -> TestResult {
    let (mut editor, mut catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    // 1,234 s : 30 trames entières à 25 i/s, et 0,034 s de reste.
    lasting(&mut catalog, &media, Timecode::new(1_234, 1_000)?)?;
    edit(
        &mut editor,
        &catalog,
        overwrite_on_v1(&json!({ "media_id": media })),
    )?;
    let expected = TimeRange::new(Timecode::ZERO, Timecode::new(6, 5)?)?;
    assert_eq!(last_source(&editor)?, expected);
    Ok(())
}

#[test]
fn a_source_with_a_start_only_plays_the_rest_down_to_a_frame() -> TestResult {
    let (mut editor, mut catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    lasting(&mut catalog, &media, Timecode::new(1_234, 1_000)?)?;
    let source = json!({ "media_id": media, "start": "0.5" });
    edit(&mut editor, &catalog, overwrite_on_v1(&source))?;
    // 0,734 s de reste : 18 trames.
    let expected = TimeRange::new(Timecode::new(1, 2)?, Timecode::new(18, 25)?)?;
    assert_eq!(last_source(&editor)?, expected);
    Ok(())
}

#[test]
fn a_source_with_a_duration_only_starts_at_zero() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let source = json!({ "media_id": media, "duration": "1.2" });
    edit(&mut editor, &catalog, overwrite_on_v1(&source))?;
    let expected = TimeRange::new(Timecode::ZERO, Timecode::new(6, 5)?)?;
    assert_eq!(last_source(&editor)?, expected);
    Ok(())
}

#[test]
fn a_media_shorter_than_a_frame_is_refused_as_an_empty_range() -> TestResult {
    let (mut editor, mut catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    lasting(&mut catalog, &media, Timecode::new(1, 100)?)?;
    let refused = refusal(
        &mut editor,
        &catalog,
        overwrite_on_v1(&json!({ "media_id": media })),
    )?;
    assert_eq!(refused.code, "empty_range", "{refused:?}");
    Ok(())
}

#[test]
fn a_source_naming_no_media_or_two_is_refused_by_its_own_code() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let missing = refusal(
        &mut editor,
        &catalog,
        overwrite_on_v1(&json!({ "start": "0" })),
    )?;
    assert_eq!(missing.code, "missing_media", "{missing:?}");
    let both = json!({ "media_id": media, "path": "/nulle/part.wav" });
    let twice = refusal(&mut editor, &catalog, overwrite_on_v1(&both))?;
    assert_eq!(twice.code, "exclusive_params", "{twice:?}");
    assert_eq!(twice.details, Some(json!({ "parameter": "source.path" })));
    Ok(())
}

#[test]
fn a_name_no_track_carries_is_refused_and_writes_nothing() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let arguments = json!({ "op": "split", "track": "V9", "at": "1" });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "unknown_track_name", "{refused:?}");
    assert_eq!(refused.details, Some(json!({ "name": "V9" })));
    assert_eq!(clips(&editor).len(), 2);
    Ok(())
}

#[test]
fn a_name_two_tracks_carry_is_refused_with_both_identifiers() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let added = edit(
        &mut editor,
        &catalog,
        json!({ "op": "add_track", "kind": "video", "name": "V1" }),
    )?;
    let arguments = json!({ "op": "set_track", "track": "V1", "muted": true });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "ambiguous_track_name", "{refused:?}");
    let details = refused.details.ok_or("refus sans détails")?;
    assert_eq!(
        details["tracks"][1], added["created_track_ids"][0],
        "{details}"
    );
    Ok(())
}

#[test]
fn a_duck_names_the_speaking_track_by_its_name() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    for (kind, name) in [("audio", "Voix"), ("audio", "Musique")] {
        edit(
            &mut editor,
            &catalog,
            json!({ "op": "add_track", "kind": kind, "name": name }),
        )?;
    }
    let duck = json!({ "under_track": "Voix", "depth": 12 });
    let arguments = json!({ "op": "set_track", "track": "Musique", "duck": duck });
    let response = edit(&mut editor, &catalog, arguments)?;
    assert_eq!(response["history_position"], json!(3), "{response}");
    let timeline = editor.timeline();
    let music = timeline.track_named("Musique")?;
    let duck = timeline
        .track(music)
        .and_then(|track| track.duck)
        .ok_or("sans ducking")?;
    assert_eq!(duck.under, timeline.track_named("Voix")?);
    Ok(())
}
