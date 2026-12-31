//! Chaque opération de montage, appliquée puis défaite, rend la forme
//! d'avant, et refaite, celle d'après.

use crate::catalog::MediaCatalog;
use crate::editor::tests::{editor, fade, layer, media, placed, seconds, seconds_at, shape, span};
use crate::error::HistoryError;
use crate::timeline::TrimMode;
use crate::track::TrackKind;
use crate::trim::Edge;

use super::*;

type TestResult = Result<(), Error>;

/// Une piste vidéo `[0, 4)` avec un fondu sur une coupe en 2 s après
/// scission, une piste audio `[0, 4)` liée à la moitié gauche, et une
/// piste de titres avec un calque en `[1, 2)` : neuf opérations.
fn stacked(editor: &mut Editor) -> Result<(TrackId, Clip, Clip), Error> {
    let (video, image) = placed(editor, 0, 4)?;
    editor.split(video, seconds(2)?)?;
    editor.set_transition(video, seconds(2)?, fade(1, 2)?)?;
    let (_, sound) = placed(editor, 0, 4)?;
    editor.link(&[image.id, sound.id])?;
    let text = editor.add_track(TrackKind::Text, "T")?;
    let layer = layer(editor, seconds(1)?, seconds(1)?)?;
    editor.add_layer(text, layer)?;
    Ok((video, image, sound))
}

#[test]
fn insert_undoes_the_split_clip_and_its_transition_on_every_rippled_track() -> TestResult {
    let mut editor = editor()?;
    let (video, _, _) = stacked(&mut editor)?;
    let before = shape(editor.timeline());
    for ripple_all_tracks in [false, true] {
        let inserted = seconds_at(&mut editor, 9, 1)?;
        let insertion = Insertion {
            track: video,
            at: seconds(1)?,
            ripple_all_tracks,
        };
        assert_eq!(editor.insert(inserted.clone(), insertion)?, inserted.id);
        let after = shape(editor.timeline());
        assert_ne!(after, before);
        editor.undo()?;
        assert_eq!(
            shape(editor.timeline()),
            before,
            "ripple_all_tracks: {ripple_all_tracks}"
        );
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after);
        editor.undo()?;
    }
    Ok(())
}

#[test]
fn overwrite_undoes_what_it_covered_trimmed_and_split() -> TestResult {
    let mut editor = editor()?;
    let (video, _, _) = stacked(&mut editor)?;
    let before = shape(editor.timeline());
    let written = seconds_at(&mut editor, 9, 1)?;
    editor.overwrite(video, Timecode::new(2, 5)?, written)?;
    let after = shape(editor.timeline());
    assert_ne!(after, before);
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), before);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after);
    Ok(())
}

#[test]
fn split_undoes_both_halves_and_the_group_of_the_right_ones() -> TestResult {
    let mut editor = editor()?;
    let (video, _, _) = stacked(&mut editor)?;
    let before = shape(editor.timeline());
    editor.split(video, seconds(1)?)?;
    assert_eq!(
        editor.timeline().link_groups().count(),
        2,
        "les moitiés droites liées"
    );
    let after = shape(editor.timeline());
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), before);
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after);
    Ok(())
}

#[test]
fn trim_undoes_the_members_and_the_transitions_with_and_without_ripple() -> TestResult {
    let mut editor = editor()?;
    let (_, image, sound) = stacked(&mut editor)?;
    let catalog: MediaCatalog = [media(image.media, 8)?, media(sound.media, 8)?]
        .into_iter()
        .collect();
    let before = shape(editor.timeline());
    for (edge, delta, mode) in [
        (Edge::In, 1, TrimMode::Plain),
        (Edge::Out, -1, TrimMode::Plain),
        (Edge::Out, -1, TrimMode::Ripple),
    ] {
        let trim = Trim {
            edge,
            delta: Timecode::new(delta * 2, 5)?,
            mode,
        };
        editor.trim(image.id, trim, &catalog)?;
        let after = shape(editor.timeline());
        assert_ne!(after, before, "{trim:?}");
        editor.undo()?;
        assert_eq!(shape(editor.timeline()), before, "{trim:?}");
        editor.redo()?;
        assert_eq!(shape(editor.timeline()), after, "{trim:?}");
        editor.undo()?;
    }
    Ok(())
}

#[test]
fn a_zero_trim_and_a_refused_edit_leave_nothing_to_undo() -> TestResult {
    let mut editor = editor()?;
    let (video, image, _) = stacked(&mut editor)?;
    let before = shape(editor.timeline());
    let still = Trim {
        edge: Edge::In,
        delta: Timecode::new(0, 1)?,
        mode: TrimMode::Plain,
    };
    editor.trim(image.id, still, &media(image.media, 8)?)?;
    assert!(matches!(
        editor.split(video, seconds(2)?),
        Err(Error::AtBoundary { .. })
    ));
    let twin = seconds_at(&mut editor, 0, 1)?;
    assert_eq!(
        editor.overwrite(
            video,
            seconds(0)?,
            Clip {
                id: image.id,
                ..twin
            }
        ),
        Err(Error::DuplicateClip { id: image.id })
    );
    assert_eq!(
        editor.lift(video, span(0, 1)?).and_then(|()| editor.undo()),
        Ok(EditKind::Lift)
    );
    assert_eq!(shape(editor.timeline()), before);
    for _ in 0..9 {
        editor.undo()?;
    }
    assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
    Ok(())
}
