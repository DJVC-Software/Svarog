//! Le verrou par l'API publique : ce que son fichier déclare, ce que sa
//! libération laisse, et le critère d'acceptation du ticket — deux
//! processus, le second refusé pendant que le premier vit, servi après sa
//! mort.
//!
//! Le premier processus est ce binaire de test relancé sur son seul test
//! ignoré, `hold_the_lock_until_killed` : un vrai processus, tué pour de
//! bon. Écrire un PID inexistant dans le fichier ne prouverait pas la même
//! chose — le verrou ne juge pas un PID, il tient un descripteur que l'OS
//! rend à la mort de qui le tenait.

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use svarog_project::{Error, ProjectLock};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le projet que le processus tenant doit verrouiller. Absente, il n'a
/// rien à tenir.
const HOLDER_PROJECT: &str = "SVAROG_LOCK_HOLDER_PROJECT";

/// Le test ignoré qui sert de processus tenant, tel que le filtre exact de
/// `libtest` le nomme.
const HOLDER_TEST: &str = "hold_the_lock_until_killed";

/// Au-delà, le processus tenant est tenu pour perdu, et le test qui
/// l'attendait échoue au lieu de rester suspendu.
const HOLDER_DEADLINE: Duration = Duration::from_secs(30);

// Un dossier par test, dans le dossier temporaire du système : deux tests
// ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-project-lock-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le fichier de verrou du projet, nommé ici plutôt que demandé au code
/// qu'on juge.
fn lock_of(project: &Path) -> PathBuf {
    let mut name = OsString::from(project.as_os_str());
    name.push(".lock");
    PathBuf::from(name)
}

/// Ce que le fichier de verrou déclare, ou `None` s'il n'existe pas, est
/// vide, ou ne porte pas du JSON.
fn declaration(project: &Path) -> Option<Value> {
    let bytes = fs::read(lock_of(project)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn unix_now() -> Result<u64, Box<dyn StdError>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

/// Le processus tenant. Tué et attendu à la chute : un test qui échoue ne
/// laisse pas derrière lui un processus qui tient un verrou.
struct Holder(Child);

impl Holder {
    /// Relance ce binaire de test sur son seul test ignoré, et rend la
    /// main quand le verrou du projet est pris pour de bon.
    fn spawn(project: &Path) -> Result<Self, Box<dyn StdError>> {
        let child = Command::new(std::env::current_exe()?)
            .args([HOLDER_TEST, "--exact", "--ignored", "--test-threads=1"])
            .env(HOLDER_PROJECT, project)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let holder = Self(child);
        holder.wait_until_held(project)?;
        Ok(holder)
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }

    /// Tue le processus tenant et attend sa fin : l'OS a rendu ses
    /// fichiers, donc son verrou, quand cette fonction rend la main.
    fn kill(&mut self) -> io::Result<()> {
        self.0.kill()?;
        self.0.wait()?;
        Ok(())
    }

    /// Le verrou est pris quand son fichier déclare le PID de l'enfant.
    fn wait_until_held(&self, project: &Path) -> Result<(), Box<dyn StdError>> {
        let deadline = Instant::now() + HOLDER_DEADLINE;
        while Instant::now() < deadline {
            if declaration(project).and_then(|held| held["pid"].as_u64()) == Some(self.pid().into())
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(format!(
            "le processus tenant n'a pas pris le verrou de {}",
            project.display()
        )
        .into())
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        // Déjà tué par le test, le plus souvent ; l'échec est alors
        // « processus déjà attendu », et il n'y a rien à en faire.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_lock_file_is_a_sibling_of_the_project_and_declares_this_process() -> TestResult {
    let dir = temp_dir("declaration")?;
    let project = dir.join("projet.svarog");
    let before = unix_now()?;
    let lock = ProjectLock::acquire(&project)?;
    let after = unix_now()?;
    let held = declaration(&project).ok_or("aucune déclaration")?;
    assert_eq!(held["pid"].as_u64(), Some(std::process::id().into()));
    assert!(
        held["host"].as_str().is_some_and(|host| !host.is_empty()),
        "{held}"
    );
    let since = held["since"].as_u64().ok_or("aucun horodatage")?;
    assert!((before..=after).contains(&since), "{since} hors de l'appel");
    drop(lock);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn releasing_the_lock_empties_its_file_instead_of_removing_it() -> TestResult {
    let dir = temp_dir("liberation")?;
    let project = dir.join("projet.svarog");
    drop(ProjectLock::acquire(&project)?);
    let lock = lock_of(&project);
    assert!(lock.is_file(), "{} effacé", lock.display());
    let left = fs::read_to_string(&lock)?;
    assert!(left.is_empty(), "le fichier déclare encore : {left}");
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_project_whose_lock_was_released_locks_again() -> TestResult {
    let dir = temp_dir("reprise")?;
    let project = dir.join("projet.svarog");
    drop(ProjectLock::acquire(&project)?);
    let again = ProjectLock::acquire(&project);
    assert!(again.is_ok(), "{:?}", again.err());
    drop(again);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// SV-394 : un verrou vidé, encore tenu un instant par la copie d'un
/// descripteur — ce qu'un processus lancé par un autre fil garde jusqu'à
/// son `exec` —, est pris dès qu'elle se ferme.
///
/// La copie est imitée par un second `flock` sur le fichier vide, rendu
/// 100 ms plus tard. La mutation qu'il tue : la prise d'un seul essai, qui
/// rend `Locked` sans tenant.
#[test]
fn a_released_lock_still_held_for_an_instant_is_taken_once_free() -> TestResult {
    let dir = temp_dir("relache")?;
    let project = dir.join("projet.svarog");
    drop(ProjectLock::acquire(&project)?);
    let lingering = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_of(&project))?;
    // Bloquant : un processus que lance un autre test peut tenir lui aussi
    // une copie du verrou qu'on vient de rendre, le temps de son `exec`.
    lingering.lock()?;
    let released = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        drop(lingering);
    });
    let again = ProjectLock::acquire(&project);
    released
        .join()
        .map_err(|_| "le fil qui relâche a paniqué")?;
    assert!(again.is_ok(), "{:?}", again.err());
    drop(again);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le critère d'acceptation, premier temps : le second processus est
/// refusé, et le refus nomme le premier.
#[test]
fn a_second_process_is_refused_while_the_first_holds_the_lock() -> TestResult {
    let dir = temp_dir("occupe")?;
    let project = dir.join("projet.svarog");
    let holder = Holder::spawn(&project)?;
    let error = ProjectLock::acquire(&project)
        .err()
        .ok_or("verrou accordé deux fois")?;
    let Error::Locked { by_pid, since } = &error else {
        return Err(format!("refus d'une autre nature : {error}").into());
    };
    assert_eq!(*by_pid, Some(holder.pid()));
    let now = unix_now()?;
    assert!(since.is_some_and(|since| since <= now), "{since:?}");
    assert_eq!(
        error.to_string(),
        format!(
            "projet déjà ouvert par le processus {} depuis {}",
            holder.pid(),
            since.ok_or("aucun horodatage")?
        )
    );
    drop(holder);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le critère d'acceptation, second temps : le premier processus mort, le
/// second ouvre — sans que rien n'ait jugé son PID.
#[test]
fn the_lock_of_a_dead_process_is_taken_over() -> TestResult {
    let dir = temp_dir("perime")?;
    let project = dir.join("projet.svarog");
    let mut holder = Holder::spawn(&project)?;
    let dead = holder.pid();
    holder.kill()?;
    let taken = ProjectLock::acquire(&project)?;
    let held = declaration(&project).ok_or("aucune déclaration")?;
    assert_eq!(held["pid"].as_u64(), Some(std::process::id().into()));
    assert_ne!(held["pid"].as_u64(), Some(dead.into()));
    drop(taken);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le processus tenant des deux tests ci-dessus, pas un test : relancé par
/// eux sur son nom exact, il prend le verrou du projet que
/// `SVAROG_LOCK_HOLDER_PROJECT` nomme et attend d'être tué. Ignoré, donc
/// jamais joué par `just check` ; sans cette variable, il n'a rien à
/// tenir et rend la main tout de suite.
#[test]
#[ignore = "processus tenant des tests du verrou, lancé par eux"]
fn hold_the_lock_until_killed() -> TestResult {
    let Some(project) = std::env::var_os(HOLDER_PROJECT) else {
        return Ok(());
    };
    let _held = ProjectLock::acquire(Path::new(&project))?;
    // Le test qui l'a lancé le tue ; ce délai n'est là que pour qu'un
    // processus tenant oublié ne survive pas à la séance.
    thread::sleep(HOLDER_DEADLINE * 2);
    Ok(())
}
