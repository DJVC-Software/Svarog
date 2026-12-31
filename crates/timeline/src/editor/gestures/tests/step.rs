//! `split_all` en un pas : un retour défait toutes ses coupes, une reprise
//! les remet sous les mêmes identifiants, un refus sur l'une n'en écrit
//! aucune, et un geste qui ne coupe rien ne pose rien.

use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::editor::tests::{editor, editor_of, seconds, seconds_at, shape};
use crate::error::{Error, HistoryError};
use crate::ids::TrackId;
use crate::track::TrackKind;

type TestResult = Result<(), Error>;

/// Quatre pistes vidéo, un clip de 5 s en `[0, 5)` sur chacune.
fn four(editor: &mut Editor) -> Result<Vec<TrackId>, Error> {
    let mut tracks = Vec::new();
    for name in ["V1", "V2", "V3", "V4"] {
        let track = editor.add_track(TrackKind::Video, name)?;
        let clip = seconds_at(editor, 0, 5)?;
        editor.add_clip(track, clip)?;
        tracks.push(track);
    }
    Ok(tracks)
}

/// Quatre coupes, un pas : le rang avance d'un, un retour les défait toutes
/// et nomme le geste, refaire les remet toutes, moitiés droites comprises
/// sous les identifiants que le geste a rendus.
#[test]
fn four_cuts_in_one_gesture_are_one_step_that_one_undo_takes_back() -> TestResult {
    let mut editor = editor()?;
    let tracks = four(&mut editor)?;
    let (before, rank) = (shape(editor.timeline()), editor.history_position());
    let halves = editor.split_all(&tracks, seconds(1)?)?;
    assert_eq!(halves.len(), 4, "une paire par piste");
    assert_eq!(editor.history_position(), rank + 1);
    assert_eq!(editor.next_undo(), Some(EditKind::SplitAll));
    let after = shape(editor.timeline());
    assert_eq!(editor.undo(), Ok(EditKind::SplitAll));
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(editor.history_position(), rank);
    assert_eq!(editor.redo(), Ok(EditKind::SplitAll));
    assert_eq!(shape(editor.timeline()), after);
    Ok(())
}

/// La troisième des quatre pistes n'existe pas : les deux premières ont été
/// coupées quand elle refuse. Rien n'est écrit, le rang ne bouge pas, et ce
/// qui pouvait se refaire le peut toujours.
#[test]
fn a_refusal_after_two_cuts_writes_nothing_and_keeps_the_redo() -> TestResult {
    let mut editor = editor()?;
    let mut tracks = four(&mut editor)?;
    editor.rename_track(tracks[0], "Caméra")?;
    editor.undo()?;
    let (before, rank) = (shape(editor.timeline()), editor.history_position());
    let ghost: TrackId = editor.fresh()?;
    tracks[2] = ghost;
    let refused = editor.split_all(&tracks, seconds(1)?);
    assert_eq!(refused, Err(Error::UnknownTrack { track: ghost }));
    assert_eq!(shape(editor.timeline()), before, "deux coupes subsistent");
    assert_eq!(editor.history_position(), rank);
    assert_eq!(editor.next_redo(), Some(EditKind::RenameTrack));
    Ok(())
}

/// La troisième des quatre pistes est verrouillée : nommée, elle est
/// refusée après deux coupes, et même en 7 s, où rien ne la traverse.
/// Rien n'est écrit, sur aucune piste.
#[test]
fn a_locked_track_named_is_refused_and_nothing_is_cut() -> TestResult {
    let mut editor = editor()?;
    let tracks = four(&mut editor)?;
    editor.set_locked(tracks[2], true)?;
    let (before, rank) = (shape(editor.timeline()), editor.history_position());
    for at in [1, 7] {
        let refused = editor.split_all(&tracks, seconds(at)?);
        let locked = Error::TrackLocked { track: tracks[2] };
        assert_eq!(refused, Err(locked), "en {at} s");
        assert_eq!(shape(editor.timeline()), before, "en {at} s");
        assert_eq!(editor.history_position(), rank, "en {at} s");
    }
    Ok(())
}

/// Profondeur de deux : un renommage, puis un geste de quatre coupes. Le
/// geste n'occupe qu'un pas, et le renommage se défait encore après lui.
#[test]
fn a_gesture_takes_one_step_of_the_depth_whatever_its_size() -> TestResult {
    let mut editor = editor_of(2)?;
    let tracks = four(&mut editor)?;
    editor.rename_track(tracks[0], "Caméra")?;
    editor.split_all(&tracks, seconds(1)?)?;
    assert_eq!(editor.undo(), Ok(EditKind::SplitAll));
    assert_eq!(editor.undo(), Ok(EditKind::RenameTrack));
    assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
    Ok(())
}

/// Aucune piste n'a de clip sous l'instant, ou aucune piste n'est nommée :
/// le geste n'écrit rien, ne pose aucun pas, et ne ferme pas ce qui
/// pouvait se refaire.
#[test]
fn a_gesture_that_writes_nothing_posts_no_step() -> TestResult {
    let mut editor = editor()?;
    let tracks = four(&mut editor)?;
    editor.rename_track(tracks[0], "Caméra")?;
    editor.undo()?;
    let (before, rank) = (shape(editor.timeline()), editor.history_position());
    assert_eq!(editor.split_all(&tracks, seconds(7)?), Ok(Vec::new()));
    assert_eq!(editor.split_all(&[], seconds(1)?), Ok(Vec::new()));
    assert_eq!(shape(editor.timeline()), before);
    assert_eq!(editor.history_position(), rank);
    assert_eq!(editor.next_redo(), Some(EditKind::RenameTrack));
    Ok(())
}
