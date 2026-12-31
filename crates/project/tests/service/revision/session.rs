//! Le projet que le service sert : le créer, l'ouvrir, le fermer changent
//! ce qui est servi ; le sauvegarder écrit le fichier sans rien en changer.

use std::fs;

use svarog_project::Error;

use crate::{TestResult, new_project, service, temp_dir};

/// Tue : la création, l'ouverture ou la fermeture qui n'avancent pas la
/// révision.
#[test]
fn creating_closing_and_opening_a_project_each_move_the_revision() -> TestResult {
    let dir = temp_dir("revision-cycle")?;
    let path = dir.join("projet.svarog");
    let mut service = service(&dir)?;
    let mut read = vec![service.revision()];
    service.new_project(new_project("Cycle")?, &path)?;
    read.push(service.revision());
    service.save()?;
    service.close();
    read.push(service.revision());
    service.open(&path, &[])?;
    read.push(service.revision());
    assert!(
        read.is_sorted_by(|before, after| before < after),
        "{read:?}"
    );
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : la sauvegarde qui avance la révision.
#[test]
fn saving_leaves_the_revision() -> TestResult {
    let dir = temp_dir("revision-sauvegarde")?;
    let mut service = service(&dir)?;
    service.new_project(new_project("Sauvegarde")?, &dir.join("projet.svarog"))?;
    let revision = service.revision();
    service.save()?;
    assert_eq!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Fermer sans projet ne ferme rien ; une création refusée parce qu'un
/// projet est ouvert, une ouverture refusée parce que le fichier manque,
/// n'ouvrent rien.
///
/// Tue : la fermeture qui avance la révision sans projet, la création ou
/// l'ouverture qui l'avancent avant d'avoir ouvert.
#[test]
fn closing_nothing_and_refused_openings_leave_the_revision() -> TestResult {
    let dir = temp_dir("revision-refus-ouverture")?;
    let mut service = service(&dir)?;
    let revision = service.revision();
    service.close();
    let missing = service.open(&dir.join("absent.svarog"), &[]);
    assert!(
        matches!(&missing, Err(Error::Unreadable { .. })),
        "{missing:?}"
    );
    assert_eq!(service.revision(), revision);

    service.new_project(new_project("Premier")?, &dir.join("premier.svarog"))?;
    let revision = service.revision();
    let second = service.new_project(new_project("Second")?, &dir.join("second.svarog"));
    assert!(
        matches!(&second, Err(Error::AlreadyOpen { .. })),
        "{second:?}"
    );
    assert_eq!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
