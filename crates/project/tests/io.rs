//! `save` et `load` par l'API publique : l'aller-retour, la sauvegarde de
//! la version précédente, un renommage qui échoue entre l'écriture et le
//! nom final, un fichier qui viole une règle de la timeline rendu avec son
//! rapport, un fichier absent nommé par son chemin. L'interruption jouée
//! sur la première moitié de `save`, non publique, est dans
//! `src/io/tests.rs`.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use svarog_project::{
    Anywhere, Error, LanguageTag, Project, ProjectMeta, SubtitleMode, SubtitleStyle, SubtitleTrack,
    load, save,
};
use svarog_timeline::{ViolationKind, fixtures};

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

/// Le nom du projet écrit en `path`, lu par `load`.
fn name_at(path: &Path) -> Result<String, Box<dyn StdError>> {
    Ok(load(path, &[], &Anywhere)?.project.metadata.name)
}

#[test]
fn save_then_load_reads_back_the_same_project_without_violations() -> TestResult {
    let dir = temp_dir("roundtrip")?;
    let path = dir.join("projet.svarog");
    let project = project("Aller-retour")?;
    save(&project, &path)?;
    assert_eq!(fs::read_to_string(&path)?, project.to_json()?);
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(report.project.to_json()?, project.to_json()?);
    assert_eq!(report.project.schema_version(), project.schema_version());
    assert_eq!(report.violations, []);
    assert!(
        !dir.join("projet.svarog.tmp").exists(),
        "le provisoire est renommé"
    );
    assert!(
        !dir.join("projet.svarog.bak").exists(),
        "pas de version précédente à garder"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Les pistes de sous-titres passent par le fichier, avec leur mode et
/// leur style.
///
/// Le projet en mémoire n'est pas ce qui s'écrit : `save` écrit un miroir
/// aux chemins de médias relatifs (`io/paths.rs`, `Written`) et `load`
/// relit un second miroir (`io/load.rs`, `Stored`). Un champ oublié dans
/// l'un des deux ne se voit nulle part ailleurs : le projet relu revient
/// alors sans ses pistes, ou le fichier est refusé.
#[test]
fn subtitle_tracks_survive_the_file() -> TestResult {
    let dir = temp_dir("sous-titres")?;
    let path = dir.join("projet.svarog");
    let mut project = project("Sous-titres")?;
    project.subtitles.insert(
        LanguageTag::parse("fr")?,
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
    );
    project.subtitles.insert(
        LanguageTag::parse("sr-Latn")?,
        SubtitleTrack {
            mode: SubtitleMode::BurnIn {
                style: SubtitleStyle {
                    positions: Vec::new(),
                    font: "DejaVu Sans".to_owned(),
                    size: NonZeroU32::new(48).ok_or("taille nulle")?,
                    margin: 40,
                    preset: None,
                    karaoke: None,
                },
            },
        },
    );
    save(&project, &path)?;
    let read = load(&path, &[], &Anywhere)?.project;
    assert_eq!(read.subtitles, project.subtitles);
    assert_eq!(
        read.subtitles
            .keys()
            .map(LanguageTag::as_str)
            .collect::<Vec<&str>>(),
        ["fr", "sr-Latn"],
        "l'index est trié par étiquette"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_second_save_keeps_the_previous_version_in_bak_and_only_that_one() -> TestResult {
    let dir = temp_dir("backup")?;
    let path = dir.join("projet.svarog");
    let backup = dir.join("projet.svarog.bak");
    save(&project("v1")?, &path)?;
    save(&project("v2")?, &path)?;
    assert_eq!(name_at(&path)?, "v2");
    assert_eq!(
        name_at(&backup)?,
        "v1",
        "la sauvegarde est la version précédente"
    );
    save(&project("v3")?, &path)?;
    assert_eq!(name_at(&path)?, "v3");
    assert_eq!(name_at(&backup)?, "v2", "la dernière seulement");
    let mut names: Vec<String> = fs::read_dir(&dir)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<_>>()?;
    names.sort();
    assert_eq!(names, ["projet.svarog", "projet.svarog.bak"]);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le renommage vers `.bak` est rendu impossible — un dossier non vide
/// porte ce nom — pour que `save` échoue entre l'écriture du provisoire
/// et le nom final : l'ancien fichier est intact et lisible, le provisoire
/// n'est pas laissé, l'erreur nomme ce qui a été refusé.
#[test]
fn a_rename_that_fails_after_the_write_leaves_the_previous_file_intact_and_readable() -> TestResult
{
    let dir = temp_dir("rename")?;
    let path = dir.join("projet.svarog");
    let backup = dir.join("projet.svarog.bak");
    save(&project("v1")?, &path)?;
    let before = fs::read_to_string(&path)?;
    fs::create_dir(&backup)?;
    fs::write(backup.join("occupé"), "")?;
    let refused = save(&project("v2")?, &path);
    assert!(
        matches!(&refused, Err(Error::Unwritable { path, .. }) if *path == backup),
        "{refused:?}"
    );
    assert!(
        refused
            .err()
            .map(|error| error.to_string())
            .is_some_and(|message| message.starts_with(&format!("écrire {} : ", backup.display()))),
        "le message nomme le chemin refusé"
    );
    assert_eq!(
        fs::read_to_string(&path)?,
        before,
        "l'ancien fichier est intact"
    );
    assert_eq!(name_at(&path)?, "v1", "et lisible");
    assert!(
        !dir.join("projet.svarog.tmp").exists(),
        "le provisoire est effacé"
    );
    assert!(backup.is_dir(), "et rien d'autre n'a bougé");
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le second clip de `simple_cut`, `[2, 5)`, avancé à 1 s : il chevauche
/// le premier, `[0, 2)`. `from_json` le refuse ; `load` rend le projet tel
/// que le fichier le porte et nomme la violation avec lui.
#[test]
fn a_forged_overlap_is_reported_with_the_project_where_from_json_refuses_it() -> TestResult {
    let dir = temp_dir("overlap")?;
    let path = dir.join("projet.svarog");
    let json = project("Forgé")?.to_json()?;
    let forged = json.replacen("\"position\": \"2/1\"", "\"position\": \"1/1\"", 1);
    assert_ne!(forged, json);
    let refused = Project::from_json(&forged)
        .err()
        .map(|error| error.to_string());
    assert!(
        refused.as_deref().is_some_and(|message| message
            .starts_with("projet en JSON : piste TrackId(0) : les clips ClipId(1) et ClipId(3)")),
        "{refused:?} : en JSON, la règle refuse"
    );
    fs::write(&path, &forged)?;
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(
        report.project.to_json()?,
        forged,
        "le projet rendu est celui du fichier, chevauchement compris"
    );
    let messages: Vec<String> = report.violations.iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        ["piste TrackId(0) : les clips ClipId(1) et ClipId(3) se chevauchent"]
    );
    assert!(matches!(report.violations[0].kind, ViolationKind::Overlap));
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le sort d'un projet au schéma courant dont une borne tombe entre deux
/// trames : il se relit **à l'identique**, la grille ne monte pas le
/// schéma, et `load` nomme chaque borne hors trame. Ni refus à
/// l'ouverture — un montage de deux heures deviendrait inouvrable, et le
/// seul recours serait un éditeur de texte —, ni calage silencieux. Écrit
/// avant SV-266, le même projet est au schéma 1 : son passage par la
/// chaîne des migrations est éprouvé dans `tests/migrations.rs`.
#[test]
fn a_forged_off_frame_bound_reads_back_identical_and_is_named() -> TestResult {
    let dir = temp_dir("off-frame")?;
    let path = dir.join("projet.svarog");
    let json = project("Hors trame")?.to_json()?;
    // `simple_cut` est à 25 i/s : 41/20 s vaut 51,25 trames, entre la 51e
    // et la 52e. Le second clip y commence et finit en 101/20 s.
    let forged = json.replacen("\"position\": \"2/1\"", "\"position\": \"41/20\"", 1);
    assert_ne!(forged, json);
    assert!(
        Project::from_json(&forged).is_ok(),
        "la lecture avec règles accepte : la trame n'est pas un invariant d'état"
    );
    fs::write(&path, &forged)?;
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(
        report.project.to_json()?,
        forged,
        "le projet rendu est celui du fichier, à l'octet"
    );
    // Comparée à la version que porte le texte écrit, et non à un
    // littéral : la règle est que la grille n'ajoute aucune étape, quel que
    // soit le schéma courant (SV-147 a monté le schéma à 2).
    let written: serde_json::Value = serde_json::from_str(&forged)?;
    assert_eq!(
        Some(u64::from(report.project.schema_version())),
        written["schema_version"].as_u64(),
        "aucune montée de schéma"
    );
    let messages: Vec<String> = report.violations.iter().map(ToString::to_string).collect();
    assert_eq!(
        messages,
        [
            "piste TrackId(0) : 41/20 s hors trame : trame précédente 51/25 s à 25/1 i/s",
            "piste TrackId(0) : 101/20 s hors trame : trame précédente 126/25 s à 25/1 i/s",
        ]
    );
    assert!(matches!(
        report.violations[0].kind,
        ViolationKind::OffFrame { .. }
    ));
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_missing_file_is_unreadable_by_its_path() -> TestResult {
    let dir = temp_dir("missing")?;
    let path = dir.join("absent.svarog");
    let error = load(&path, &[], &Anywhere).err().ok_or("accepté")?;
    assert!(
        matches!(&error, Error::Unreadable { path: refused, source }
            if *refused == path && source.kind() == io::ErrorKind::NotFound),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .starts_with(&format!("lire {} : ", path.display())),
        "{error}"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}
