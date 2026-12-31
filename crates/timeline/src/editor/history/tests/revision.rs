//! La révision (SV-276) : ce qui avance à chaque écriture de la timeline,
//! là où le rang se tait, et ne bouge sur rien d'autre.
//!
//! Aucune valeur n'est attendue : la révision ne se lit que comparée à
//! elle-même, avant et après.

use crate::editor::tests::editor_of;

use super::*;

/// Au palier de la profondeur, une écriture fait oublier la plus ancienne
/// et laisse le rang où il est.
///
/// Tue : la révision lue sur le rang, l'écriture qui ne l'avance pas.
#[test]
fn a_write_at_the_depth_moves_the_revision_though_the_rank_stays() -> TestResult {
    let mut editor = editor_of(2)?;
    let video = editor.add_track(TrackKind::Video, "V1")?;
    editor.rename_track(video, "Caméra A")?;
    let (rank, revision) = (editor.history_position(), editor.revision());
    editor.set_muted(video, true)?;
    assert_eq!(editor.history_position(), rank, "le rang reste au palier");
    assert_ne!(editor.revision(), revision);
    Ok(())
}

/// Un retour puis une écriture de même nature rendent le même rang et le
/// même nom sur une autre timeline (SV-269).
///
/// Tue : la révision lue sur le rang.
#[test]
fn an_undo_then_a_write_of_the_same_kind_moves_the_revision_though_the_rank_reads_the_same()
-> TestResult {
    let mut editor = editor()?;
    editor.add_track(TrackKind::Video, "V1")?;
    editor.add_track(TrackKind::Video, "V2")?;
    let rank = (editor.history_position(), editor.next_undo());
    let revision = editor.revision();
    editor.undo()?;
    editor.add_track(TrackKind::Audio, "A1")?;
    assert_eq!((editor.history_position(), editor.next_undo()), rank);
    assert_ne!(editor.revision(), revision);
    Ok(())
}

/// Un retour rend la timeline d'avant l'écriture, mais une lecture faite
/// entre les deux l'a vue autre : la révision avance, elle ne revient pas
/// à celle d'avant. Le refait avance de même.
///
/// Tue : le retour ou le refait qui ne l'avancent pas, le retour qui la
/// fait reculer.
#[test]
fn undo_and_redo_each_move_the_revision_forward() -> TestResult {
    let mut editor = editor()?;
    let mut read = vec![editor.revision()];
    editor.add_track(TrackKind::Video, "V1")?;
    read.push(editor.revision());
    editor.undo()?;
    read.push(editor.revision());
    editor.redo()?;
    read.push(editor.revision());
    assert!(
        read.is_sorted_by(|before, after| before < after),
        "{read:?}"
    );
    Ok(())
}

/// Une opération qui aboutit sans rien écrire ne pose pas de pas : le
/// retrait d'un fondu qui n'est pas là, un second verrouillage.
///
/// Tue : l'avance posée hors du pas, sur toute commande qui aboutit.
#[test]
fn an_operation_that_writes_nothing_leaves_the_revision() -> TestResult {
    let mut editor = editor()?;
    let (video, _) = placed(&mut editor, 0, 4)?;
    let revision = editor.revision();
    assert_eq!(editor.remove_transition(video, seconds(4)?), None);
    assert_eq!(editor.revision(), revision, "aucun fondu à retirer");
    editor.set_locked(video, true)?;
    let revision = editor.revision();
    editor.set_locked(video, true)?;
    assert_eq!(editor.revision(), revision, "déjà verrouillée");
    Ok(())
}

/// Un refus n'écrit rien : une opération que le domaine refuse, un retour
/// sans rien à défaire, un refait sans rien à refaire. Tirer un
/// identifiant n'est pas une écriture : il n'avance que le générateur, que
/// seule la forme sérialisée de la timeline porte.
///
/// Tue : l'avance posée avant le jugement de l'opération, du retour ou du
/// refait.
#[test]
fn a_refusal_leaves_the_revision() -> TestResult {
    let mut editor = editor()?;
    let revision = editor.revision();
    let absent: TrackId = editor.fresh()?;
    assert_eq!(
        editor.rename_track(absent, "Caméra A"),
        Err(Error::UnknownTrack { track: absent })
    );
    assert_eq!(editor.undo(), Err(HistoryError::NothingToUndo.into()));
    assert_eq!(editor.redo(), Err(HistoryError::NothingToRedo.into()));
    assert_eq!(editor.revision(), revision);
    Ok(())
}
