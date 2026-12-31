//! Le groupe, éprouvé par les sélections qui le forment : un pas quel que
//! soit le nombre de ses commandes, ses inverses joués à rebours et refaits
//! dans l'ordre, sur une piste comme sur plusieurs, rien d'écrit sur le
//! refus d'une commande après que d'autres ont écrit, et rien de gardé
//! quand aucune n'a écrit. La coupe de plusieurs pistes, qui n'est pas un
//! groupe, est éprouvée dans `gestures/tests.rs`.

use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::editor::tests::{editor, editor_of, seconds_at, shape};
use crate::error::{Error, HistoryError};
use crate::ids::{ClipId, TrackId};
use crate::track::TrackKind;

type TestResult = Result<(), Error>;

/// Un retrait de sélection, et l'étiquette du pas qu'il pose.
type Removal = (fn(&mut Editor, &[ClipId]) -> Result<(), Error>, EditKind);

/// Les deux retraits d'une sélection : en refermant, en laissant les trous.
const REMOVALS: [Removal; 2] = [
    (Editor::ripple_delete_clips, EditKind::RippleDeleteClips),
    (Editor::lift_clips, EditKind::LiftClips),
];

/// Une piste vidéo `name` de trois clips bout à bout : `[0, 2)`, `[2, 4)`,
/// `[4, 6)`.
fn row(editor: &mut Editor, name: &str) -> Result<(TrackId, Vec<ClipId>), Error> {
    let track = editor.add_track(TrackKind::Video, name)?;
    let mut ids = Vec::new();
    for at in [0, 2, 4] {
        let clip = seconds_at(editor, at, 2)?;
        editor.add_clip(track, clip.clone())?;
        ids.push(clip.id);
    }
    Ok((track, ids))
}

/// Deux retraits sur une même piste : chacun se défait en remettant la
/// piste telle qu'il l'a trouvée. Joués dans l'ordre de l'écriture, le
/// dernier remis serait l'état d'après le premier retrait ; refaits à
/// rebours, celui d'avant le second.
#[test]
fn the_inverses_play_backwards_and_redo_plays_forwards() -> TestResult {
    let mut editor = editor()?;
    let (_, clips) = row(&mut editor, "V")?;
    let before = shape(editor.timeline());
    editor.ripple_delete_clips(&clips[..2])?;
    let after = shape(editor.timeline());
    assert_ne!(after, before);
    editor.undo()?;
    assert_eq!(shape(editor.timeline()), before, "défait à rebours");
    editor.redo()?;
    assert_eq!(shape(editor.timeline()), after, "refait dans l'ordre");
    Ok(())
}

/// Le premier clip de chacune de trois pistes, retiré d'un geste : un
/// retour remet les trois pistes, et refaire les retire des trois, non de
/// la seule que le dernier retrait a touchée.
#[test]
fn a_selection_over_three_tracks_is_undone_and_redone_whole() -> TestResult {
    for (removal, kind) in REMOVALS {
        let mut editor = editor()?;
        let mut selection = Vec::new();
        for name in ["V1", "V2", "V3"] {
            selection.push(row(&mut editor, name)?.1[0]);
        }
        let (before, rank) = (shape(editor.timeline()), editor.history_position());
        removal(&mut editor, &selection)?;
        let after = shape(editor.timeline());
        assert_eq!(editor.history_position(), rank + 1, "{kind:?} : un pas");
        assert_eq!(editor.undo(), Ok(kind));
        assert_eq!(shape(editor.timeline()), before, "{kind:?} défait");
        assert_eq!(editor.redo(), Ok(kind));
        assert_eq!(shape(editor.timeline()), after, "{kind:?} refait");
    }
    Ok(())
}

/// Un renommage défait, puis une sélection qui nomme le premier plan, la
/// première voix, et le premier plan encore, déjà retiré : refusée après
/// deux retraits. Rien n'est écrit, le rang ne bouge pas, et ce qui
/// pouvait se refaire le peut toujours.
#[test]
fn a_refusal_after_two_removals_writes_nothing_and_keeps_the_redo() -> TestResult {
    for (removal, kind) in REMOVALS {
        let mut editor = editor()?;
        let (video, shots) = row(&mut editor, "V")?;
        let (_, voices) = row(&mut editor, "A")?;
        editor.rename_track(video, "Caméra")?;
        editor.undo()?;
        let (before, rank) = (shape(editor.timeline()), editor.history_position());
        let refused = removal(&mut editor, &[shots[0], voices[0], shots[0]]);
        let unknown = Error::UnknownClip { clip: shots[0] };
        assert_eq!(refused, Err(unknown), "{kind:?}");
        assert_eq!(
            shape(editor.timeline()),
            before,
            "{kind:?} : retraits subsistants"
        );
        assert_eq!(editor.history_position(), rank, "{kind:?}");
        assert_eq!(editor.next_redo(), Some(EditKind::RenameTrack), "{kind:?}");
    }
    Ok(())
}

/// Profondeur de deux : un renommage, puis une sélection de quatre clips.
/// Le geste n'occupe qu'un pas, et le renommage se défait encore après lui.
#[test]
fn a_selection_takes_one_step_of_the_depth_whatever_its_size() -> TestResult {
    let mut editor = editor_of(2)?;
    let (video, shots) = row(&mut editor, "V")?;
    let (_, voices) = row(&mut editor, "A")?;
    editor.rename_track(video, "Caméra")?;
    editor.lift_clips(&[shots[0], shots[1], shots[2], voices[0]])?;
    assert_eq!(editor.undo(), Ok(EditKind::LiftClips));
    assert_eq!(editor.undo(), Ok(EditKind::RenameTrack));
    assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
    Ok(())
}

/// Une sélection vide : aucune commande, donc aucune écriture. Le geste
/// aboutit, ne pose aucun pas, et ne ferme pas ce qui pouvait se refaire.
#[test]
fn an_empty_selection_posts_no_step() -> TestResult {
    for (removal, kind) in REMOVALS {
        let mut editor = editor()?;
        let (video, _) = row(&mut editor, "V")?;
        editor.rename_track(video, "Caméra")?;
        editor.undo()?;
        let (before, rank) = (shape(editor.timeline()), editor.history_position());
        assert_eq!(removal(&mut editor, &[]), Ok(()), "{kind:?}");
        assert_eq!(shape(editor.timeline()), before, "{kind:?}");
        assert_eq!(editor.history_position(), rank, "{kind:?} : aucun pas");
        assert_eq!(editor.next_redo(), Some(EditKind::RenameTrack), "{kind:?}");
    }
    Ok(())
}
