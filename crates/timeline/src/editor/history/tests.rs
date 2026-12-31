//! L'étiquette d'un pas : ce que défaire et refaire nomment, et les deux
//! rangs.
//!
//! Ce que l'historique garde d'une opération, c'est son inverse ; ces
//! tests éprouvent qu'il en garde aussi le nom, que l'inverse ne saurait
//! pas dire — quinze des trente-trois opérations se défont par le même
//! instantané, qui ne distingue pas un `lift` d'un `extract`. Ce qui se lit
//! de l'historique sans le parcourir est dans `rank`, et ce qui fait avancer
//! la révision dans `revision`.

use crate::editor::tests::{editor, placed, seconds, span};
use crate::ids::TrackId;
use crate::track::TrackKind;

use super::*;

mod labels;
mod rank;
mod revision;

type TestResult = Result<(), Error>;

/// Une piste vidéo et un clip de quatre secondes dessus : deux pas
/// d'historique, `AddTrack` puis `AddClip`.
fn ready(editor: &mut Editor) -> Result<TrackId, Error> {
    let (video, _) = placed(editor, 0, 4)?;
    Ok(video)
}

#[test]
fn undo_names_the_operation_undone_not_the_inverse_played() -> TestResult {
    let mut editor = editor()?;
    editor.add_track(TrackKind::Video, "V1")?;
    // L'inverse gardé est un `RemoveTrack` : le lire lui donnerait le nom
    // du retrait, indiscernable d'avoir défait un vrai `remove_track`.
    assert_eq!(editor.undo(), Ok(EditKind::AddTrack));
    Ok(())
}

#[test]
fn redo_names_the_same_operation_as_undo() -> TestResult {
    let mut editor = editor()?;
    let video = ready(&mut editor)?;
    editor.split(video, seconds(2)?)?;
    assert_eq!(editor.undo(), Ok(EditKind::Split));
    assert_eq!(editor.redo(), Ok(EditKind::Split), "l'étiquette a suivi");
    assert_eq!(editor.undo(), Ok(EditKind::Split));
    Ok(())
}

#[test]
fn a_snapshot_inverse_still_names_its_operation() -> TestResult {
    let mut editor = editor()?;
    let video = ready(&mut editor)?;
    editor.split(video, seconds(2)?)?;
    editor.lift(video, span(0, 1)?)?;
    editor.extract(span(1, 2)?)?;
    let spare = editor.add_track(TrackKind::Audio, "A1")?;
    assert!(editor.remove_track(spare).is_some());
    // `Split`, `Lift`, `Extract` et `RemoveTrack` se défont par le même
    // `Restore` : une étiquette prise sur l'inverse les confondrait.
    let undone = [
        editor.undo()?,
        editor.undo()?,
        editor.undo()?,
        editor.undo()?,
        editor.undo()?,
    ];
    assert_eq!(
        undone,
        [
            EditKind::RemoveTrack,
            EditKind::AddTrack,
            EditKind::Extract,
            EditKind::Lift,
            EditKind::Split,
        ]
    );
    Ok(())
}

#[test]
fn an_operation_that_writes_nothing_is_not_labelled_in_the_history() -> TestResult {
    let mut editor = editor()?;
    let video = ready(&mut editor)?;
    editor.set_locked(video, true)?;
    let rank = editor.history_position();
    editor.set_locked(video, true)?;
    assert_eq!(editor.history_position(), rank, "rien n'a été écrit");
    assert_eq!(editor.undo(), Ok(EditKind::SetLocked));
    assert_eq!(
        editor.undo(),
        Ok(EditKind::AddClip),
        "un seul pas pour les deux verrouillages"
    );
    Ok(())
}

#[test]
fn redo_position_counts_what_was_undone_and_a_write_closes_it() -> TestResult {
    let mut editor = editor()?;
    assert_eq!(editor.redo_position(), 0, "rien n'a été défait");
    ready(&mut editor)?;
    assert_eq!(editor.redo_position(), 0, "deux écritures, rien à refaire");
    editor.undo()?;
    assert_eq!(editor.redo_position(), 1);
    editor.undo()?;
    assert_eq!(editor.redo_position(), 2);
    editor.redo()?;
    assert_eq!(editor.redo_position(), 1);
    editor.add_track(TrackKind::Audio, "A1")?;
    assert_eq!(
        editor.redo_position(),
        0,
        "une écriture ferme ce qui pouvait se refaire"
    );
    assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
    Ok(())
}
