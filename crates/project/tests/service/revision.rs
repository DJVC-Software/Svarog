//! La révision du service (SV-276) : ce qui avance quand ce qu'il sert
//! change, et sur rien d'autre. Ici le montage ; à côté, `session.rs` — le
//! projet créé, ouvert, fermé, sauvegardé — et `attached.rs` — ce qui
//! s'ajoute au projet hors du montage, médias et sous-titres.
//!
//! Aucune valeur n'est attendue : la révision ne se lit que comparée à
//! elle-même, avant et après. Le rang d'historique ne suffit pas à le dire
//! (Écarts de SV-269) : la révision du service suit celle de l'éditeur.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;

use svarog_project::{Error, ProjectService};
use svarog_timeline::{Editor, Timecode, TrackKind};

use crate::{HISTORY, TestResult, new_project, service, temp_dir};

mod attached;
mod session;

/// Un service sous `dir`, son projet neuf `projet.svarog` ouvert.
fn opened(dir: &Path) -> Result<ProjectService, Box<dyn StdError>> {
    let mut service = service(dir)?;
    service.new_project(new_project("Révision")?, &dir.join("projet.svarog"))?;
    Ok(service)
}

/// Tue : la commande qui n'avance pas la révision.
#[test]
fn a_command_that_writes_moves_the_revision() -> TestResult {
    let dir = temp_dir("revision-ecriture")?;
    let mut service = opened(&dir)?;
    let revision = service.revision();
    service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Au palier de la profondeur, une écriture laisse le rang où il est.
///
/// Tue : la révision du service jugée sur le rang de l'éditeur.
#[test]
fn a_command_at_the_depth_moves_the_revision_though_the_rank_stays() -> TestResult {
    let dir = temp_dir("revision-palier")?;
    let mut service = opened(&dir)?;
    let video = service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    for step in 0..HISTORY {
        service.command(|editor| editor.set_muted(video, step % 2 == 0))?;
    }
    let (rank, revision) = (service.editor()?.history_position(), service.revision());
    service.command(|editor| editor.rename_track(video, "Caméra A"))?;
    assert_eq!(
        service.editor()?.history_position(),
        rank,
        "le rang reste au palier"
    );
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une commande qui aboutit sans rien écrire — le retrait d'un fondu qui
/// n'est pas là — n'a rien changé : le cas qui piège qui déduirait
/// l'écriture du succès.
///
/// Tue : la révision avancée sur toute commande qui aboutit.
#[test]
fn a_command_that_writes_nothing_leaves_the_revision() -> TestResult {
    let dir = temp_dir("revision-sans-effet")?;
    let mut service = opened(&dir)?;
    let video = service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    let revision = service.revision();
    let removed =
        service.command(|editor| Ok(editor.remove_transition(video, Timecode::new(1, 1)?)))?;
    assert_eq!(removed, None, "aucun fondu à retirer");
    assert_eq!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : la révision avancée sur toute commande, refusée ou non.
#[test]
fn a_refused_command_leaves_the_revision() -> TestResult {
    let dir = temp_dir("revision-refus")?;
    let mut service = opened(&dir)?;
    let revision = service.revision();
    let refused = service.command(Editor::undo);
    assert!(
        matches!(&refused, Err(Error::Command { .. })),
        "{refused:?}"
    );
    assert_eq!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une commande qui écrit puis refuse a écrit : c'est un parcours
/// d'historique entamé, que `timeline_undo` en plusieurs pas peut rendre.
///
/// Tue : la révision avancée sur le seul succès de la commande.
#[test]
fn a_command_refused_after_a_first_write_still_moves_the_revision() -> TestResult {
    let dir = temp_dir("revision-entamee")?;
    let mut service = opened(&dir)?;
    service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    let revision = service.revision();
    let refused = service.command(|editor| {
        editor.undo()?;
        editor.undo()
    });
    assert!(
        matches!(&refused, Err(Error::Command { .. })),
        "{refused:?}"
    );
    assert!(
        service.editor()?.timeline().tracks().is_empty(),
        "le premier retour a défait la piste"
    );
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une écriture dont la sauvegarde automatique échoue a écrit : le refus
/// revient, la piste est posée. Un dossier non vide au nom de la sauvegarde
/// automatique en refuse le renommage.
///
/// Tue : la révision avancée après la sauvegarde automatique.
#[test]
fn a_write_whose_autosave_fails_still_moves_the_revision() -> TestResult {
    let dir = temp_dir("revision-autosave")?;
    let autosave = dir.join("projet.autosave.svarog");
    fs::create_dir_all(&autosave)?;
    fs::write(autosave.join("occupé"), "")?;
    let mut service = opened(&dir)?;
    let revision = service.revision();
    let refused = service.command(|editor| editor.add_track(TrackKind::Video, "V1"));
    assert!(
        matches!(&refused, Err(Error::Unwritable { path, .. }) if *path == autosave),
        "{refused:?}"
    );
    assert_eq!(service.editor()?.timeline().tracks().len(), 1);
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
