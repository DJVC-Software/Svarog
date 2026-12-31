//! L'interruption entre l'écriture et le renommage, jouée pour de bon : la
//! première moitié de `save` (`write_temp`) s'exécute, la seconde jamais —
//! ce qu'un processus tué à cet instant laisse sur le disque, sans panne
//! simulée par un chemin impossible. Ici, dans le crate, parce que cette
//! moitié n'est pas publique ; le reste du comportement de `save` et
//! `load` se prouve par l'API publique dans `tests/io.rs`.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::PathBuf;

use svarog_timeline::fixtures;

use crate::domain::{Project, ProjectMeta};
use crate::io::save::write_temp;
use crate::io::{load, save};
use crate::port::Anywhere;

type TestResult = Result<(), Box<dyn StdError>>;

// Un dossier par test, dans le dossier temporaire du système : deux tests
// ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("svarog-project-io-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Un projet nommé `name` sur la timeline `simple_cut`, aux dates fixées.
fn project(name: &str) -> Result<Project, Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: name.to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    Ok(Project::new(metadata, fixtures::simple_cut()?))
}

/// Le critère d'acceptation du ticket : le provisoire est écrit en entier,
/// rien n'est renommé, et l'ancien fichier est intact et lisible — le
/// provisoire n'est pas pris pour le projet.
#[test]
fn an_interruption_between_writing_and_renaming_leaves_the_previous_file_intact_and_readable()
-> TestResult {
    let dir = temp_dir("interruption")?;
    let path = dir.join("projet.svarog");
    save(&project("v1")?, &path)?;
    let before = fs::read_to_string(&path)?;
    let temp = write_temp(&project("v2")?, &path)?;
    // Le processus tombe ici : la seconde moitié ne joue pas.
    assert_eq!(temp, dir.join("projet.svarog.tmp"));
    assert_eq!(
        fs::read_to_string(&temp)?,
        project("v2")?.to_json()?,
        "le provisoire est entier"
    );
    assert_eq!(
        fs::read_to_string(&path)?,
        before,
        "l'ancien fichier est intact"
    );
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(
        report.project.metadata.name, "v1",
        "et lisible : le provisoire n'est pas pris pour le projet"
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(
        !dir.join("projet.svarog.bak").exists(),
        "rien n'a été renommé"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Après l'interruption, la sauvegarde suivante reprend le provisoire
/// laissé et aboutit ; sa sauvegarde est la version d'avant
/// l'interruption, pas le provisoire.
#[test]
fn the_save_after_an_interruption_takes_over_the_leftover_temp_and_keeps_the_previous_version()
-> TestResult {
    let dir = temp_dir("reprise")?;
    let path = dir.join("projet.svarog");
    save(&project("v1")?, &path)?;
    let before = fs::read_to_string(&path)?;
    let temp = write_temp(&project("v2")?, &path)?;
    save(&project("v3")?, &path)?;
    assert_eq!(load(&path, &[], &Anywhere)?.project.metadata.name, "v3");
    assert!(!temp.exists(), "le provisoire laissé est repris");
    assert_eq!(
        fs::read_to_string(dir.join("projet.svarog.bak"))?,
        before,
        "la sauvegarde garde la version précédente, pas le provisoire"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}
