//! La sauvegarde automatique par l'API publique : l'intervalle qui retient
//! une écriture et celui qui la laisse passer, le fichier frère nommé par
//! le projet, l'effacement après une sauvegarde explicite et la commande
//! qui suit, et ce que le chargement dit d'un fichier plus récent que le
//! projet.
//!
//! L'horloge est donnée, jamais lue : chaque instant est celui d'une
//! commande, et aucun test n'attend. Les dates de dernière écriture des
//! fichiers sont posées de même — deux écritures successives peuvent
//! porter la même, la granularité de l'horloge du système de fichiers
//! étant plus grossière que l'écart entre elles.

use std::error::Error as StdError;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use svarog_project::{Anywhere, Autosave, Project, ProjectMeta, load, save};
use svarog_timeline::fixtures;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'intervalle du critère d'acceptation : cinq secondes entre deux
/// écritures.
const INTERVAL: Duration = Duration::from_secs(5);

// Un dossier par test, dans le dossier temporaire du système : deux tests
// ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-project-autosave-{}-{name}",
        std::process::id()
    ));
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

/// Le nom du projet écrit en `path`, lu par `load` : ce qu'une écriture a
/// laissé se relit comme un projet.
fn name_at(path: &Path) -> Result<String, Box<dyn StdError>> {
    Ok(load(path, &[], &Anywhere)?.project.metadata.name)
}

/// Les noms des fichiers du dossier, triés.
fn file_names(dir: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<_>>()?;
    names.sort();
    Ok(names)
}

/// Pose la date de dernière écriture d'un fichier, en secondes Unix.
fn set_modified(path: &Path, seconds: u64) -> io::Result<()> {
    File::options()
        .write(true)
        .open(path)?
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}

/// Le critère d'acceptation du ticket : deux commandes en une seconde,
/// intervalle de cinq — la seconde n'écrit pas, et le fichier porte encore
/// ce que la première y a mis.
#[test]
fn two_commands_within_the_interval_write_the_autosave_once() -> TestResult {
    let dir = temp_dir("intervalle")?;
    let path = dir.join("projet.svarog");
    let mut autosave = Autosave::new(INTERVAL, &path);
    let first = Instant::now();
    autosave.record(&project("première commande")?, first)?;
    autosave.record(
        &project("seconde commande")?,
        first + Duration::from_secs(1),
    )?;
    assert_eq!(
        name_at(&dir.join("projet.autosave.svarog"))?,
        "première commande",
        "la seconde commande n'écrit pas"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// L'intervalle écoulé, la commande écrit : cinq secondes après la
/// première, l'attente est finie, pas encore dépassée.
#[test]
fn a_command_at_the_end_of_the_interval_writes_the_autosave_again() -> TestResult {
    let dir = temp_dir("intervalle-ecoule")?;
    let path = dir.join("projet.svarog");
    let mut autosave = Autosave::new(INTERVAL, &path);
    let first = Instant::now();
    autosave.record(&project("première commande")?, first)?;
    autosave.record(
        &project("sixième commande")?,
        first + Duration::from_secs(5),
    )?;
    assert_eq!(
        name_at(&dir.join("projet.autosave.svarog"))?,
        "sixième commande"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le fichier est le frère du projet, nommé par lui (ADR 0005), et porte
/// le projet tel qu'une sauvegarde explicite l'écrirait. Rien d'autre
/// n'est laissé : ni provisoire, ni `.bak`, ni le fichier de projet, que
/// la sauvegarde automatique ne touche jamais.
#[test]
fn the_autosave_is_the_project_written_beside_it_under_its_own_name() -> TestResult {
    let dir = temp_dir("nom")?;
    let path = dir.join("projet.svarog");
    let mut autosave = Autosave::new(INTERVAL, &path);
    assert_eq!(autosave.path(), dir.join("projet.autosave.svarog"));
    let written = project("En cours")?;
    autosave.record(&written, Instant::now())?;
    assert_eq!(
        fs::read_to_string(dir.join("projet.autosave.svarog"))?,
        written.to_json()?
    );
    assert_eq!(file_names(&dir)?, ["projet.autosave.svarog"]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une sauvegarde explicite rend la sauvegarde automatique caduque :
/// effacée, elle ne laisse que le fichier de projet, et le chargement
/// n'offre plus rien.
#[test]
fn clearing_after_an_explicit_save_removes_the_autosave() -> TestResult {
    let dir = temp_dir("effacement")?;
    let path = dir.join("projet.svarog");
    let mut autosave = Autosave::new(INTERVAL, &path);
    autosave.record(&project("en cours")?, Instant::now())?;
    save(&project("sauvegardé")?, &path)?;
    autosave.clear()?;
    assert_eq!(file_names(&dir)?, ["projet.svarog"]);
    assert!(
        !load(&path, &[], &Anywhere)?.autosave_available,
        "plus rien à reprendre après une sauvegarde explicite"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une sauvegarde explicite sans commande derrière elle n'a rien à
/// effacer : ce n'est pas une erreur, et l'appelant n'a pas à savoir si
/// une commande a eu lieu.
#[test]
fn clearing_an_autosave_that_was_never_written_is_not_an_error() -> TestResult {
    let dir = temp_dir("effacement-vide")?;
    let path = dir.join("projet.svarog");
    let mut autosave = Autosave::new(INTERVAL, &path);
    autosave.clear()?;
    assert!(file_names(&dir)?.is_empty());
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Après un effacement, la première commande écrit sans attendre
/// l'intervalle : c'est elle qui rend le fichier de projet incomplet.
#[test]
fn the_first_command_after_a_clear_writes_without_waiting_for_the_interval() -> TestResult {
    let dir = temp_dir("reprise")?;
    let path = dir.join("projet.svarog");
    let mut autosave = Autosave::new(INTERVAL, &path);
    let first = Instant::now();
    autosave.record(&project("avant la sauvegarde")?, first)?;
    save(&project("sauvegardé")?, &path)?;
    autosave.clear()?;
    autosave.record(
        &project("après la sauvegarde")?,
        first + Duration::from_secs(1),
    )?;
    assert_eq!(
        name_at(&dir.join("projet.autosave.svarog"))?,
        "après la sauvegarde"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une sauvegarde automatique écrite après le projet est ce qu'un plantage
/// a laissé : le chargement la signale, et rend le projet du fichier, pas
/// le sien.
#[test]
fn load_reports_an_autosave_written_after_the_project() -> TestResult {
    let dir = temp_dir("plus-recent")?;
    let path = dir.join("projet.svarog");
    save(&project("sauvegardé")?, &path)?;
    let mut autosave = Autosave::new(INTERVAL, &path);
    autosave.record(&project("en cours")?, Instant::now())?;
    set_modified(&path, 1_700_000_000)?;
    set_modified(&dir.join("projet.autosave.svarog"), 1_700_000_060)?;
    let report = load(&path, &[], &Anywhere)?;
    assert!(report.autosave_available);
    assert_eq!(
        report.project.metadata.name, "sauvegardé",
        "le projet rendu est celui du fichier"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une sauvegarde automatique antérieure au projet n'a rien à reprendre :
/// tout ce qu'elle portait est dans le fichier.
#[test]
fn load_reports_nothing_when_the_project_is_the_more_recent() -> TestResult {
    let dir = temp_dir("plus-ancien")?;
    let path = dir.join("projet.svarog");
    save(&project("sauvegardé")?, &path)?;
    let mut autosave = Autosave::new(INTERVAL, &path);
    autosave.record(&project("en cours")?, Instant::now())?;
    set_modified(&dir.join("projet.autosave.svarog"), 1_700_000_000)?;
    set_modified(&path, 1_700_000_060)?;
    assert!(!load(&path, &[], &Anywhere)?.autosave_available);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn load_reports_nothing_without_an_autosave() -> TestResult {
    let dir = temp_dir("sans-autosave")?;
    let path = dir.join("projet.svarog");
    save(&project("sauvegardé")?, &path)?;
    assert!(!load(&path, &[], &Anywhere)?.autosave_available);
    fs::remove_dir_all(dir)?;
    Ok(())
}
