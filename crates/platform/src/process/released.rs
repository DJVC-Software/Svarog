//! Effacer un fichier qu'un processus arrêté tenait encore ouvert.
//!
//! **Arrêté n'est pas encore sorti.** Sous Windows, un fichier ouvert sans
//! partage en effacement, comme ffmpeg ouvre sa sortie, ne s'efface pas
//! tant qu'un processus le tient (`ERROR_SHARING_VIOLATION`). L'arrêt d'un
//! [`Followed`](super::Followed) termine tout l'objet de tâche, mais
//! l'attente de `process-wrap` 10 rend la main au premier message du port
//! de l'objet, celui de l'arrivée du lanceur, sans attendre que l'objet
//! soit vide : le vrai ffmpeg derrière le lanceur de Chocolatey peut finir
//! de mourir après, sa sortie encore ouverte (SV-524). Aucun appel sûr ne
//! dit quand l'objet est vide ; le fichier, lui, le dit : il s'efface dès
//! que le dernier processus qui le tenait l'a lâché.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// Le plus longtemps qu'on attend qu'un processus arrêté lâche un fichier.
const BOUND: Duration = Duration::from_secs(10);
/// L'intervalle entre deux essais.
const STEP: Duration = Duration::from_millis(20);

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

    /// Le code du système qui dit « tenu par un autre processus » est le
    /// seul qui fasse attendre.
    #[cfg(windows)]
    #[test]
    fn only_a_sharing_violation_means_held() {
        assert!(held(&io::Error::from_raw_os_error(32)));
        assert!(!held(&io::Error::from_raw_os_error(5)));
    }
}
