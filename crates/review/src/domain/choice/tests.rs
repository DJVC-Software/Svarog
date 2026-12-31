use std::env;
use std::error::Error as StdError;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un dossier absolu sur les trois OS, sans qu'aucun disque ne soit lu.
fn folder() -> PathBuf {
    env::temp_dir().join("Vidéos")
}

fn written(path: &Path) -> Result<&str, &'static str> {
    path.to_str().ok_or("chemin hors UTF-8")
}

/// La mutation qu'il tue : le fichier écrit sans son extension.
#[test]
fn a_new_project_is_written_in_its_folder_under_its_name() -> TestResult {
    let folder = folder();
    let chosen = Choice::create(
        "  Essai  ",
        written(&folder)?,
        Format::Portrait,
        Cadence::Fps30,
    )?;
    let expected = Choice::Create {
        path: ProjectPath::new(folder.join("Essai.svarog"))?,
        draft: Draft {
            name: "Essai".to_owned(),
            format: Format::Portrait,
            cadence: Cadence::Fps30,
        },
    };
    assert_eq!(chosen, expected);
    Ok(())
}

/// La mutation qu'elle tue : `:` admis, qui sous Windows écrirait le
/// projet dans un flux de données du fichier `a`.
#[test]
fn a_name_that_is_not_a_file_name_is_refused_as_written() -> TestResult {
    let folder = folder();
    let folder = written(&folder)?;
    for name in ["a:b", "a/b", "a\\b", "..", "fin.", "a\u{7}b"] {
        let refused = Choice::create(name, folder, Format::Landscape, Cadence::Fps25);
        assert!(
            matches!(&refused, Err(ChoiceError::NameInvalid(said)) if said == name),
            "{name} : {refused:?}"
        );
    }
    let blank = Choice::create("   ", folder, Format::Landscape, Cadence::Fps25);
    assert!(matches!(blank, Err(ChoiceError::NameMissing)), "{blank:?}");
    Ok(())
}

/// La mutation qu'il tue : le dossier jamais jugé, que `ProjectPath`
/// refuserait ensuite en nommant le fichier, et non le dossier tapé.
#[test]
fn a_relative_folder_is_refused_as_typed() {
    let relative = Choice::create("Essai", "Vidéos", Format::Landscape, Cadence::Fps25);
    assert!(
        matches!(&relative, Err(ChoiceError::Path(PathError::Relative(path))) if path.as_os_str() == "Vidéos"),
        "{relative:?}"
    );
    let missing = Choice::create("Essai", "  ", Format::Landscape, Cadence::Fps25);
    assert!(
        matches!(missing, Err(ChoiceError::FolderMissing)),
        "{missing:?}"
    );
}

/// La mutation qu'il tue : tout fichier pris pour un projet.
#[test]
fn a_file_that_is_not_a_project_is_refused_and_the_extension_ignores_case() -> TestResult {
    let clip = folder().join("plan1.mp4");
    let refused = Choice::project(&clip);
    assert!(
        matches!(&refused, Err(ChoiceError::NotProject(path)) if *path == clip),
        "{refused:?}"
    );
    let upper = folder().join("ESSAI.SVAROG");
    assert_eq!(
        Choice::project(&upper)?,
        Choice::Open(ProjectPath::new(upper)?)
    );
    Ok(())
}

/// Le chemin tel que « Copier en tant que chemin d'accès » le donne.
///
/// La mutation qu'il tue : les guillemets gardés dans le chemin, qui ne
/// nomme plus aucun fichier `.svarog`.
#[test]
fn a_path_copied_with_its_quotes_opens_the_file_inside_them() -> TestResult {
    let file = folder().join("Essai.svarog");
    let copied = format!("  \"{}\" ", written(&file)?);
    assert_eq!(
        Choice::open(&copied)?,
        Choice::Open(ProjectPath::new(file)?)
    );
    let blank = Choice::open(" \"\" ");
    assert!(matches!(blank, Err(ChoiceError::FileMissing)), "{blank:?}");
    Ok(())
}
