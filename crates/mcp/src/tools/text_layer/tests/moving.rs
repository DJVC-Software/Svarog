//! L'entrée et la sortie animées (SV-427) : ce que `entrance` et `exit`
//! posent, ce qu'ils gardent absents, ce qu'ils refusent.

use serde_json::json;
use svarog_timeline::{Animation, AnimationKind, Timecode, TrackKind};

use super::{
    TestResult, create_on, created, edit, editing, layer, layer_saying, refused, track_of, written,
};

/// Après les clips, où la piste « Titres » est libre : `[5, 6)`.
const FREE: &str = "5/1";

#[test]
fn create_with_a_fade_in_of_a_quarter_second_places_it() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let more = json!({ "entrance": { "kind": "fade", "duration": "0.25" } });
    let response = edit(&mut editor, create_on(&track, FREE, &more))?;
    let placed = created(&editor, &response)?;
    let fade = Animation::new(AnimationKind::Fade, Timecode::new(1, 4)?)?;
    assert_eq!(placed.motion.entrance, Some(fade));
    assert_eq!(placed.motion.exit, None);
    Ok(())
}

#[test]
fn a_pop_without_duration_lasts_twelve_hundredths() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let more = json!({ "entrance": { "kind": "pop" } });
    let response = edit(&mut editor, create_on(&track, FREE, &more))?;
    let placed = created(&editor, &response)?;
    let entrance = placed.motion.entrance.ok_or("pas d'entrée")?;
    assert_eq!(entrance.duration(), Timecode::new(3, 25)?);
    Ok(())
}

#[test]
fn update_sets_an_exit_and_keeps_the_rest_then_none_removes_it() -> TestResult {
    let mut editor = editing()?;
    let title = layer_saying(&editor, "Titre")?;
    let id = written(title.id)?;
    let exit = json!({ "kind": "slide_left", "duration": "1/2" });
    edit(
        &mut editor,
        json!({ "op": "update", "layer_id": id, "exit": exit }),
    )?;
    let moved = layer(&editor, title.id)?;
    assert_eq!(
        moved.motion.exit.map(|exit| exit.kind),
        Some(AnimationKind::SlideLeft)
    );
    assert_eq!(moved.content(), title.content());
    let none = json!({ "op": "update", "layer_id": id, "exit": { "kind": "none" } });
    edit(&mut editor, none)?;
    assert!(layer(&editor, title.id)?.motion.is_still());
    Ok(())
}

#[test]
fn a_duration_outside_a_tenth_to_two_seconds_is_refused_as_motion_duration() -> TestResult {
    let mut editor = editing()?;
    let track = written(track_of(&editor, TrackKind::Text)?)?;
    let long = json!({ "entrance": { "kind": "zoom", "duration": "3" } });
    let refusal = refused(&mut editor, create_on(&track, FREE, &long))?;
    let named = format!("{refusal:?}");
    assert!(named.contains("motion_duration"), "{named}");
    Ok(())
}
