//! Git, pour une extension venue d'un dépôt : `git clone --depth 1` pour
//! l'installer, `git pull --ff-only` pour la mettre à jour.
//!
//! **Lancé avec un tableau d'arguments**, jamais par un shell, `--` avant
//! l'adresse pour qu'elle ne se lise jamais en option. `ext::` est fermé
//! par `-c protocol.ext.allow=never` en plus de la règle de `source.rs`,
//! et rien ne demande de mot de passe : sans `GIT_TERMINAL_PROMPT=0`, un
//! dépôt privé suspendrait l'installation sur une question que personne ne
//! voit.
//!
//! **Le trait est l'injection des épreuves** : elles clonent un dépôt
//! local, sans réseau, par la même commande.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::error::InstallError;

/// Ce qui clone et met à jour un dépôt.
pub trait Fetch: Send + Sync {
    /// Clone `address` dans `dest`, qui n'existe pas encore.
    ///
    /// # Errors
    ///
    /// [`InstallError::Git`] si git échoue ou manque.
    fn clone_repository(&self, address: &str, dest: &Path) -> Result<(), InstallError>;

    /// Avance le dépôt `dir` jusqu'à sa branche distante, sans fusion.
    ///
    /// # Errors
    ///
    /// [`InstallError::Git`] si git échoue ou manque, ou si l'avance n'est
    /// pas directe.
    fn pull(&self, dir: &Path) -> Result<(), InstallError>;
}

/// Le git du poste.
#[derive(Clone, Debug)]
pub struct Git {
    program: PathBuf,
}

impl Git {
    /// Le `git` du `PATH`.
    #[must_use]
    pub fn system() -> Self {
        Self {
            program: PathBuf::from("git"),
        }
    }

    fn run(&self, args: &[&std::ffi::OsStr]) -> Result<(), InstallError> {
        let output = Command::new(&self.program)
            .args(["-c", "protocol.ext.allow=never"])
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()
            .map_err(|error| InstallError::Git(format!("introuvable ({error})")))?;
        if output.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&output.stderr);
        let last = said.lines().rev().find(|line| !line.trim().is_empty());
        Err(InstallError::Git(
            last.unwrap_or("échec sans message").trim().to_owned(),
        ))
    }
}

impl Fetch for Git {
    fn clone_repository(&self, address: &str, dest: &Path) -> Result<(), InstallError> {
        let args = ["clone", "--depth", "1", "--no-recurse-submodules", "--"];
        let mut all: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
        all.extend([std::ffi::OsStr::new(address), dest.as_os_str()]);
        self.run(&all)
    }

    fn pull(&self, dir: &Path) -> Result<(), InstallError> {
        let args = [
            std::ffi::OsStr::new("-C"),
            dir.as_os_str(),
            std::ffi::OsStr::new("pull"),
            std::ffi::OsStr::new("--ff-only"),
        ];
        self.run(&args)
    }
}
