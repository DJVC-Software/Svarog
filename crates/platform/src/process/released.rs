//! Un fichier qu'un processus arrêté tenait encore ouvert : attendre
//! qu'il le lâche, ou l'effacer dès qu'il l'a lâché.
//!
//! **Arrêté n'est pas encore sorti.** Sous Windows, un fichier ouvert sans
//! partage en effacement, comme ffmpeg ouvre ses entrées et sa sortie, ne
//! s'efface pas tant qu'un processus le tient (`ERROR_SHARING_VIOLATION`).
//! L'arrêt d'un [`Followed`](super::Followed) ou d'un [`Tree`](super::Tree)
//! termine tout l'objet de tâche, mais l'attente de `process-wrap` 10 rend
//! la main au premier message du port de l'objet, celui de l'arrivée du
//! lanceur, sans attendre que l'objet soit vide : le vrai ffmpeg derrière
//! le lanceur de Chocolatey peut finir de mourir après (SV-524).
//!
//! **Le fichier le dit, pas l'objet de tâche** (SV-528). Même vide, un
//! objet de tâche ne dit que le départ de ses processus : dans l'ordre de
//! sortie que décrivent les sources du noyau publiées (WRK), un processus
//! quitte son objet avant que ses handles soient fermés. Le seul signe
//! exact qu'aucun processus ne tient plus un fichier est le fichier
//! lui-même : il s'ouvre sans aucun partage, ou s'efface, dès que le
//! dernier qui le tenait l'a lâché. Aucun `unsafe` pour cela.

use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

/// Le plus longtemps qu'on attend qu'un processus arrêté lâche un fichier.
const BOUND: Duration = Duration::from_secs(10);
/// L'intervalle entre deux essais.
const STEP: Duration = Duration::from_millis(20);

/// Attend qu'aucun autre processus ne tienne `path` ouvert, dix secondes
/// au plus.
///
/// # Errors
///
/// Celle de l'ouverture qui le vérifie : fichier absent, droits, ou
/// fichier toujours tenu à la borne. Sous Unix, aucune : un fichier
/// ouvert ne gêne ni son effacement ni son remplacement.
pub fn wait_released(path: &Path) -> io::Result<()> {
    let deadline = Instant::now() + BOUND;
    loop {
        match alone(path) {
            Err(error) if held(&error) && Instant::now() < deadline => thread::sleep(STEP),
            done => return done,
        }
    }
}

/// `path` ouvert sans aucun partage, et refermé aussitôt : l'ouverture
/// échoue tant qu'un autre processus le tient.
#[cfg(windows)]
fn alone(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .map(drop)
}

#[cfg(not(windows))]
// La signature de l'ouverture de Windows, pour une seule attente.
#[allow(clippy::unnecessary_wraps)]
fn alone(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Efface `path` ; tant qu'un processus le tient encore ouvert, réessaie,
/// dix secondes au plus.
///
/// # Errors
///
/// Celle de l'effacement : fichier absent, droits, ou fichier toujours
/// tenu à la borne.
pub async fn remove_released(path: &Path) -> io::Result<()> {
    let deadline = Instant::now() + BOUND;
    loop {
        match fs::remove_file(path) {
            Err(error) if held(&error) && Instant::now() < deadline => {
                tokio::time::sleep(STEP).await;
            }
            done => return done,
        }
    }
}

/// Vrai si `error` dit qu'un autre processus tient le fichier ouvert.
#[cfg(windows)]
fn held(error: &io::Error) -> bool {
    /// `ERROR_SHARING_VIOLATION` ; [`io::ErrorKind`] ne le distingue pas
    /// (`Uncategorized`).
    const SHARING_VIOLATION: i32 = 32;
    error.raw_os_error() == Some(SHARING_VIOLATION)
}

/// Sous Unix, un fichier ouvert s'efface : le refus d'un effacement
/// n'attend jamais qu'un processus lâche le fichier.
#[cfg(not(windows))]
fn held(_error: &io::Error) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_file_held_by_nobody_is_removed_at_once() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("svarog-lache-{}", std::process::id()));
        fs::write(&path, b"partiel")?;
        let started = Instant::now();
        remove_released(&path).await?;
        assert!(!path.exists());
        assert!(started.elapsed() < STEP, "aucune attente");
        Ok(())
    }

    /// Une erreur qui n'est pas celle d'un fichier tenu remonte sans
    /// attente : l'absence ne retarde pas l'échec qui l'entoure.
    #[tokio::test]
    async fn a_missing_file_is_said_without_waiting() {
        let path = std::env::temp_dir().join(format!("svarog-absent-{}", std::process::id()));
        let started = Instant::now();
        let removed = remove_released(&path).await;
        assert_eq!(
            removed.map_err(|error| error.kind()),
            Err(io::ErrorKind::NotFound)
        );
        assert!(started.elapsed() < STEP, "aucune attente");
    }

    /// Un fichier que personne ne tient est aussitôt dit libre.
    #[test]
    fn a_file_held_by_nobody_is_released_at_once() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("svarog-libre-{}", std::process::id()));
        fs::write(&path, b"morceau")?;
        let started = Instant::now();
        let released = wait_released(&path);
        fs::remove_file(&path)?;
        released?;
        assert!(started.elapsed() < STEP, "aucune attente");
        Ok(())
    }

    /// Le code du système qui dit « tenu par un autre processus » est le
    /// seul qui fasse attendre.
    #[cfg(windows)]
    #[test]
    fn only_a_sharing_violation_means_held() {
        assert!(held(&io::Error::from_raw_os_error(32)));
        assert!(!held(&io::Error::from_raw_os_error(5)));
    }
}
