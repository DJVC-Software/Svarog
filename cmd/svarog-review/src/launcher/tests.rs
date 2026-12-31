use std::env;
use std::error::Error as StdError;
use std::fs;

use svarog_review::{Cadence, ChildServer, Draft, Format, ProjectPath};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le répertoire `name`, neuf et vide.
fn empty(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = env::temp_dir().join(format!(
        "svarog-review-launcher-{name}-{}",
        std::process::id()
    ));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le projet neuf « Essai », dans `folder`.
fn create(folder: &Path) -> Result<Choice, Box<dyn StdError>> {
    Ok(Choice::Create {
        path: ProjectPath::new(folder.join("Essai.svarog"))?,
        draft: Draft {
            name: "Essai".to_owned(),
            format: Format::Portrait,
            cadence: Cadence::Fps30,
        },
    })
}

/// Le serveur de `choice`, journalisant sous `dir`.
fn serving(dir: &Path, choice: &Choice) -> Result<ChildServer, Error> {
    judge(choice)?;
    let outside = [dir.join("conversions"), dir.join("bibliotheque")];
    let roots = roots(&outside, choice);
    let program = Path::new("svarog-mcp");
    Ok(server::server(
        program,
        &roots,
        &dir.join("fenetre"),
        choice.path().clone(),
    )?)
}

/// La mutation qu'il tue : le projet absent passé au serveur, dont le
/// refus nommerait les racines et non le fichier.
#[test]
fn a_project_to_open_that_is_not_there_launches_nothing() -> TestResult {
    let dir = empty("absent")?;
    let missing = dir.join("absent.svarog");
    let refused = serving(&dir, &Choice::Open(ProjectPath::new(missing.clone())?));
    fs::remove_dir_all(&dir)?;
    assert!(
        matches!(&refused, Err(Error::Missing(path)) if *path == missing),
        "{refused:?}"
    );
    Ok(())
}

/// `project_save` écraserait sans un mot le projet qui porte déjà ce nom.
///
/// La mutation qu'il tue : un projet neuf lancé par-dessus un fichier.
#[test]
fn a_new_project_over_an_existing_file_launches_nothing() -> TestResult {
    let dir = empty("existant")?;
    let present = dir.join("Essai.svarog");
    fs::write(&present, "{}")?;
    let refused = serving(&dir, &create(&dir)?);
    fs::remove_dir_all(&dir)?;
    assert!(
        matches!(&refused, Err(Error::Exists(path)) if *path == present),
        "{refused:?}"
    );
    Ok(())
}

/// Un serveur dont la racine n'existe pas s'arrête avant `initialize`, et
/// la fenêtre ne dirait que « serveur perdu ».
///
/// La mutation qu'il tue : le dossier absent laissé au serveur.
#[test]
fn a_new_project_in_a_missing_folder_launches_nothing() -> TestResult {
    let dir = empty("sans-dossier")?;
    let folder = dir.join("absent");
    let refused = serving(&dir, &create(&folder)?);
    fs::remove_dir_all(&dir)?;
    assert!(
        matches!(&refused, Err(Error::NoFolder(path)) if *path == folder),
        "{refused:?}"
    );
    Ok(())
}

/// Le critère de SV-355 : le serveur du projet choisi a pour racine le
/// dossier du projet, celui des conversions (SV-371) et la bibliothèque
/// (SV-390), seulement eux.
///
/// La mutation qu'il tue : le fichier du projet donné pour racine, que le
/// serveur refuserait au démarrage.
#[test]
fn the_server_of_a_chosen_project_has_its_folder_the_conversions_and_the_library_for_roots()
-> TestResult {
    let dir = empty("racine")?;
    let server = serving(&dir, &create(&dir)?)?;
    let args: Vec<OsString> = server.command.get_args().map(OsString::from).collect();
    drop(server);
    fs::remove_dir_all(&dir)?;
    let conversions = dir.join("conversions").into_os_string();
    let library = dir.join("bibliotheque").into_os_string();
    let root = OsString::from("--root");
    assert_eq!(
        args,
        [
            root.clone(),
            dir.into_os_string(),
            root.clone(),
            conversions,
            root,
            library
        ]
    );
    Ok(())
}
