//! Le ménage des dossiers de tiges (SV-504) : seuls ceux des processus
//! morts s'effacent.

use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use super::{LOCK, Stash};

type TestResult = Result<(), Box<dyn Error>>;

/// Un répertoire des tiges propre à l'épreuve `name`.
fn root(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let root = std::env::temp_dir().join(format!("svarog-reserve-{name}-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    Ok(root)
}

/// Le dossier `name` sous `root`, son verrou écrit de `pid`.
fn folder(root: &Path, name: &str, pid: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = root.join(name);
    fs::create_dir(&dir)?;
    fs::write(dir.join(LOCK), pid)?;
    fs::write(dir.join("tige.pcm"), b"son")?;
    Ok(dir)
}

#[test]
fn only_the_folders_of_dead_processes_are_swept() -> TestResult {
    let root = root("balai")?;
    let dead = folder(&root, "4000000000-ab", "4000000000")?;
    let live = folder(&root, "4000000001-cd", "4000000001")?;
    let held = File::options()
        .read(true)
        .write(true)
        .open(live.join(LOCK))?;
    held.lock()?;
    let born = folder(&root, "4000000002-ef", "")?;
    let foreign = folder(&root, "autre", "4000000003")?;
    let stash = Stash::new(root.clone());
    let own = stash.dir()?;
    assert!(!dead.exists(), "le dossier d'un processus mort reste");
    assert!(
        live.join("tige.pcm").is_file(),
        "le dossier d'un vivant s'efface"
    );
    assert!(born.is_dir(), "un dossier en train de naître s'efface");
    assert!(
        foreign.is_dir(),
        "un dossier qui n'est pas d'un lecteur s'efface"
    );
    assert!(own.is_dir());
    drop((stash, held));
    fs::remove_dir_all(&root)?;
    Ok(())
}

#[test]
fn a_closed_player_leaves_no_folder_behind() -> TestResult {
    let root = root("ferme")?;
    let stash = Stash::new(root.clone());
    let dir = stash.dir()?;
    assert_eq!(stash.dir()?, dir, "un lecteur change de dossier");
    fs::write(dir.join("tige.pcm"), b"son")?;
    drop(stash);
    assert!(!dir.exists(), "le dossier d'un lecteur fermé reste");
    fs::remove_dir_all(&root)?;
    Ok(())
}
