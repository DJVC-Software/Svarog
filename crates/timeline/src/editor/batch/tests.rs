//! Un lot en un pas : un retour le défait entier, une reprise le refait, un
//! refus au rang k n'écrit rien et ne touche pas à l'historique, et un lot
//! plus long que la profondeur ne chasse pas ce qui le précède.

use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::editor::tests::{editor, editor_of, seconds_at, shape};
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::track::TrackKind;

use super::BatchRefusal;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Une opération d'un lot : renommer la piste.
type Edit = Box<dyn FnOnce(&mut Editor) -> Result<(), Error>>;

/// Renommer `track` en `name`.
fn rename(track: TrackId, name: &'static str) -> Edit {
    Box::new(move |editor: &mut Editor| editor.rename_track(track, name))
}

/// Poser un clip de 2 s en `at` secondes sur `track`.
fn place(track: TrackId, at: i64) -> Edit {
    Box::new(move |editor: &mut Editor| {
        let clip = seconds_at(editor, at, 2)?;
        editor.add_clip(track, clip)
    })
}

/// Une piste vidéo « V1 », vide.
fn one_track(editor: &mut Editor) -> Result<TrackId, Error> {
    editor.add_track(TrackKind::Video, "V1")
}

/// Deux clips et un nom en un lot : le rang avance d'un, un retour défait
/// les trois et nomme le lot, une reprise les remet.
#[test]
fn three_edits_in_a_batch_are_one_step_that_one_undo_takes_back() -> TestResult {
    let mut editor = editor()?;
    let track = one_track(&mut editor)?;
    let (before, rank) = (shape(editor.timeline()), editor.history_position());
    editor.batch([place(track, 0), place(track, 4), rename(track, "Plans")])?;
    assert_eq!(editor.history_position(), rank + 1);
    assert_eq!(editor.next_undo(), Some(EditKind::Batch));
    let after = shape(editor.timeline());
    assert_ne!(after, before, "le lot a écrit");
    assert_eq!(editor.undo()?, EditKind::Batch);
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(editor.redo()?, EditKind::Batch);
    assert_eq!(shape(editor.timeline()), after);
    Ok(())
}

/// Le troisième pose un clip sur le premier : refusé après que deux ont
/// écrit. Rien n'est écrit, le rang et la révision ne bougent pas, ce qui
/// se refaisait se refait encore, et le refus nomme le rang 2.
#[test]
fn a_refusal_at_rank_two_writes_nothing_and_keeps_the_history() -> TestResult {
    let mut editor = editor()?;
    let track = one_track(&mut editor)?;
    editor.rename_track(track, "Caméra")?;
    editor.undo()?;
    let before = shape(editor.timeline());
    let (rank, revision) = (editor.history_position(), editor.revision());
    let refused = editor.batch([place(track, 0), rename(track, "Plans"), place(track, 1)]);
    let Err(BatchRefusal { index, source }) = refused else {
        return Err("lot accepté".into());
    };
    assert_eq!(index, 2);
    assert!(matches!(source, Error::Overlap { .. }), "{source:?}");
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(editor.history_position(), rank);
    assert_eq!(editor.revision(), revision);
    assert_eq!(editor.redo()?, EditKind::RenameTrack);
    Ok(())
}

/// Rien d'écrit — le nom déjà en place —, rien de posé : ni pas, ni
/// reprise fermée.
#[test]
fn a_batch_that_writes_nothing_sets_no_step() -> TestResult {
    let mut editor = editor()?;
    let track = one_track(&mut editor)?;
    editor.rename_track(track, "Caméra")?;
    editor.undo()?;
    let rank = editor.history_position();
    editor.batch([rename(track, "V1")])?;
    editor.batch(Vec::<Edit>::new())?;
    assert_eq!(editor.history_position(), rank);
    assert_eq!(editor.redo()?, EditKind::RenameTrack);
    Ok(())
}

/// Profondeur de deux, une piste posée avant : un lot de trois clips ne
/// chasse pas la piste, et tient en un pas qu'un retour défait entier.
#[test]
fn a_batch_longer_than_the_depth_is_kept_whole_without_evicting() -> TestResult {
    let mut editor = editor_of(2)?;
    let track = one_track(&mut editor)?;
    editor.batch([place(track, 0), place(track, 2), place(track, 4)])?;
    assert_eq!(editor.history_position(), 2);
    assert_eq!(editor.undo()?, EditKind::Batch);
    let clips: Vec<ClipId> = editor
        .timeline()
        .track(track)
        .map(|track| track.clips().values().map(|clip| clip.id).collect())
        .unwrap_or_default();
    assert!(clips.is_empty(), "{clips:?}");
    assert_eq!(editor.undo()?, EditKind::AddTrack);
    Ok(())
}

/// Chaque opération rend ce qu'elle rend, dans l'ordre du lot.
#[test]
fn a_batch_returns_each_output_in_order() -> TestResult {
    let mut editor = editor()?;
    let tracks = editor.batch(
        [TrackKind::Video, TrackKind::Audio]
            .map(|kind| move |editor: &mut Editor| editor.add_track(kind, "Piste")),
    )?;
    let stacked: Vec<TrackId> = editor
        .timeline()
        .tracks()
        .iter()
        .map(crate::track::Track::id)
        .collect();
    assert_eq!(tracks, stacked);
    Ok(())
}
