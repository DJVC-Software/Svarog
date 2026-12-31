//! Le rangement d'un rendu : renommé sur un même volume, copié sous un
//! provisoire à soi d'un volume à l'autre, et jamais un nom final qui
//! désigne une copie interrompue.
//!
//! Un second volume ne se crée pas dans une épreuve : la copie se joue en
//! appelant directement ce que le rangement appelle quand le renommage
//! échoue ([`moved_by_copy`]), et l'interruption par une copie injectée qui
//! écrit la moitié puis échoue.

use std::io;

use super::super::copy::{copy_new, moved_by_copy, provisional};
use super::*;
use crate::testing::Workspace;

/// Les fichiers de `dir`, par nom.
fn names(dir: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut names = fs::read_dir(dir)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

/// Un moteur qui rend du MP3 — `ElevenLabs` — range un `.mp3`, et la
/// phrase se retrouve sous cette extension.
#[test]
fn a_phrase_is_shelved_and_found_under_the_extension_of_what_was_rendered() -> TestResult {
    let workspace = Workspace::new()?;
    let phrase = request("Dobar dan", "v", Ratio::default())?;
    let shelf = Shelf::beside(
        &workspace.path().join("projet.svarog"),
        &Provider::ElevenLabs,
        &phrase,
    );
    assert_eq!(shelf.existing(), None);
    let output = rendered(&workspace.path().join("cache"), AudioFormat::Mp3)?;
    shelf.ready()?;
    let shelved = shelf.shelve(&output)?;
    assert_eq!(
        shelved.parent(),
        Some(workspace.path().join("voix").as_path())
    );
    assert_eq!(
        shelved.extension().and_then(|ext| ext.to_str()),
        Some("mp3")
    );
    assert_eq!(fs::read(&shelved)?, b"une phrase");
    assert!(!output.path.exists(), "déplacé, pas copié");
    assert_eq!(shelf.existing(), Some(shelved));
    Ok(())
}

/// Quand le renommage échoue — d'un volume à l'autre, ou un rendu qu'un
/// autre tient ouvert —, le rangement passe par la copie, et seul le nom
/// final reste.
///
/// C'est un descripteur ouvert sans partage d'effacement qui fait échouer
/// le renommage ici, et laisse la copie se faire.
#[cfg(windows)]
#[test]
fn a_render_that_cannot_be_renamed_is_shelved_by_a_copy() -> TestResult {
    use std::os::windows::fs::OpenOptionsExt;

    /// `FILE_SHARE_READ` seul : lire, oui ; effacer ou renommer, non.
    const FILE_SHARE_READ: u32 = 1;

    let workspace = Workspace::new()?;
    let phrase = request("Dobar dan", "v", Ratio::default())?;
    let shelf = Shelf::beside(
        &workspace.path().join("projet.svarog"),
        &Provider::Piper,
        &phrase,
    );
    let output = rendered(&workspace.path().join("cache"), AudioFormat::Wav)?;
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&output.path)?;
    // L'oracle : le renommage échoue bien tant que le rendu est tenu.
    let probe = workspace.path().join("sonde.bin");
    assert!(fs::rename(&output.path, &probe).is_err());

    shelf.ready()?;
    let shelved = shelf.shelve(&output)?;
    drop(held);
    assert_eq!(fs::read(&shelved)?, b"une phrase");
    let file = shelved.file_name().ok_or("nom absent")?.to_string_lossy();
    assert_eq!(names(&workspace.path().join("voix"))?, [file.into_owned()]);
    Ok(())
}

/// Une copie qui s'interrompt ne laisse rien sous le nom final, ni son
/// provisoire ; le rendu payé reste au cache.
#[test]
fn an_interrupted_copy_leaves_neither_the_final_name_nor_its_provisional_file() -> TestResult {
    let workspace = Workspace::new()?;
    let output = rendered(&workspace.path().join("cache"), AudioFormat::Wav)?;
    let dir = workspace.path().join("voix");
    fs::create_dir_all(&dir)?;
    let cut = |_: &Path, to: &Path| -> io::Result<u64> {
        fs::write(to, b"une ph")?;
        Err(io::Error::other("copie coupée"))
    };

    let moved = moved_by_copy(&output.path, &dir.join("phrase.wav"), cut);

    assert!(moved.is_err(), "{moved:?}");
    assert_eq!(names(&dir)?, Vec::<String>::new());
    assert!(output.path.is_file(), "le rendu reste au cache");
    Ok(())
}

/// Une copie qui aboutit laisse le nom final seul, entier, et retire le
/// rendu du cache.
#[test]
fn a_copy_leaves_only_the_final_name_and_takes_the_render_out_of_the_cache() -> TestResult {
    let workspace = Workspace::new()?;
    let output = rendered(&workspace.path().join("cache"), AudioFormat::Wav)?;
    let dir = workspace.path().join("voix");
    fs::create_dir_all(&dir)?;
    let target = dir.join("phrase.wav");

    moved_by_copy(&output.path, &target, copy_new)?;

    assert_eq!(fs::read(&target)?, b"une phrase");
    assert_eq!(names(&dir)?, ["phrase.wav"]);
    assert!(!output.path.exists(), "le rendu a quitté le cache");
    Ok(())
}

/// Le provisoire est à ce processus, à côté du nom final : deux serveurs
/// qui rangent la même phrase ne se partagent pas un fichier en cours.
#[test]
fn the_provisional_name_belongs_to_this_process() -> TestResult {
    let target = Path::new("voix").join("phrase.wav");
    let partial = provisional(&target);
    let name = partial
        .file_name()
        .ok_or("nom absent")?
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("phrase.wav.partiel-"), "{name}");
    assert!(
        name.contains(&format!("-{}-", std::process::id())),
        "{name}"
    );
    assert_eq!(partial.parent(), target.parent());
    Ok(())
}

/// Un provisoire déjà là n'est jamais réécrit : la copie refuse, et ce
/// qu'un autre écrivait reste tel quel.
#[test]
fn a_provisional_file_already_there_is_never_overwritten() -> TestResult {
    let workspace = Workspace::new()?;
    let output = rendered(&workspace.path().join("cache"), AudioFormat::Wav)?;
    let taken = workspace.path().join("pris.partiel");
    fs::write(&taken, b"un autre")?;

    let copied = copy_new(&output.path, &taken);

    assert_eq!(
        copied.map_err(|error| error.kind()).err(),
        Some(io::ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read(&taken)?, b"un autre");
    Ok(())
}
