//! Ce que l'historique dit sans être parcouru (SV-269) : le nom de ce qui
//! tomberait de chaque côté, et ce que les deux rangs ne disent pas.
//!
//! Chaque nom attendu est un littéral, puis ce que le parcours rend
//! ensuite : lire un nom puis faire tomber l'opération doit nommer la
//! même.

use crate::editor::tests::{editor_of, shape};

use super::*;

/// Les deux rangs et les deux noms, dans l'ordre où l'éditeur les lit.
fn rank(editor: &Editor) -> (usize, usize, Option<EditKind>, Option<EditKind>) {
    (
        editor.history_position(),
        editor.redo_position(),
        editor.next_undo(),
        editor.next_redo(),
    )
}

#[test]
fn a_history_nothing_has_touched_names_nothing_on_either_side() -> TestResult {
    assert_eq!(rank(&editor()?), (0, 0, None, None));
    Ok(())
}

/// Tue : les deux piles échangées, le plus ancien fait lu au lieu du
/// dernier, le premier défait au lieu du dernier.
#[test]
fn the_next_names_are_those_undo_and_redo_then_return() -> TestResult {
    let mut editor = editor()?;
    let video = ready(&mut editor)?;
    editor.split(video, seconds(2)?)?;
    assert_eq!(editor.next_undo(), Some(EditKind::Split));
    assert_eq!(editor.next_redo(), None, "rien n'a été défait");
    assert_eq!(editor.undo(), Ok(EditKind::Split));
    assert_eq!(editor.next_undo(), Some(EditKind::AddClip));
    assert_eq!(editor.next_redo(), Some(EditKind::Split));
    assert_eq!(editor.undo(), Ok(EditKind::AddClip));
    assert_eq!(
        editor.next_redo(),
        Some(EditKind::AddClip),
        "le dernier défait"
    );
    assert_eq!(editor.redo(), Ok(EditKind::AddClip));
    Ok(())
}

/// L'inverse gardé d'un ajout de piste est un retrait : le nom à refaire
/// est celui de l'ajout.
#[test]
fn undoing_an_added_track_leaves_the_addition_to_redo_not_the_removal() -> TestResult {
    let mut editor = editor()?;
    editor.add_track(TrackKind::Video, "V1")?;
    editor.undo()?;
    assert_eq!(rank(&editor), (0, 1, None, Some(EditKind::AddTrack)));
    Ok(())
}

/// Au palier de la profondeur, une écriture ne change pas le rang : seul le
/// nom la dit. Tout défaire ensuite laisse un historique vide du côté
/// « à défaire », qui se distingue d'un historique neuf par l'autre côté.
#[test]
fn at_the_depth_a_write_keeps_the_rank_and_only_the_name_moves() -> TestResult {
    let mut editor = editor_of(2)?;
    let video = editor.add_track(TrackKind::Video, "V1")?;
    editor.rename_track(video, "Caméra A")?;
    assert_eq!(rank(&editor), (2, 0, Some(EditKind::RenameTrack), None));
    editor.set_muted(video, true)?;
    assert_eq!(rank(&editor), (2, 0, Some(EditKind::SetMuted), None));
    editor.undo()?;
    editor.undo()?;
    assert_eq!(rank(&editor), (0, 2, None, Some(EditKind::RenameTrack)));
    Ok(())
}

/// Le rang n'est pas une version : un retour en arrière puis une écriture
/// de même nature rendent le même rang, et le même nom, sur une autre
/// timeline.
#[test]
fn an_undo_then_a_write_of_the_same_kind_reads_the_same_rank_on_another_state() -> TestResult {
    let mut editor = editor()?;
    editor.add_track(TrackKind::Video, "V1")?;
    editor.add_track(TrackKind::Video, "V2")?;
    let (read, drawn) = (rank(&editor), shape(editor.timeline()));
    editor.undo()?;
    editor.add_track(TrackKind::Audio, "A1")?;
    assert_eq!(rank(&editor), read);
    assert_ne!(shape(editor.timeline()), drawn);
    Ok(())
}
