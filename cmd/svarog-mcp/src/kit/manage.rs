//! `svarog-mcp extension install|list|update|remove` (SV-511) et
//! `catalogue` (SV-529) : le gestionnaire de Réglages › Extensions, en
//! ligne de commande, par le même service (`svarog_review::Installer`).
//! `install <nom>` prend le paquet du catalogue quand le mot n'est ni un
//! chemin ni une adresse.
//!
//! **Installer n'active pas** : la confiance donnée à une extension
//! qu'on remplace est oubliée, et l'activation reste le geste de
//! Réglages, qui montre sa commande (ADR 0019).
//!
//! **La ligne de commande n'arrête aucun processus** : seule la fenêtre en
//! lance, et seule elle sait lesquels tournent. `remove` désactive
//! l'extension et efface son dossier ; une fenêtre qui l'avait lancée
//! l'arrête à Recharger, ou en fermant son projet.

mod report;

use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use svarog_review::{Found, InstallError, Installer, PackageError, Trust, scan};

/// Ce que la ligne `extension …` demande, hors `new`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Manage {
    /// Installe ce que nomme la source ; `replace` remplace un nom pris.
    Install { source: String, replace: bool },
    /// Liste les extensions installées.
    List,
    /// Liste les paquets du catalogue.
    Catalogue,
    /// Met à jour l'extension nommée.
    Update(String),
    /// Retire l'extension nommée ; `yes` sans demander.
    Remove { name: String, yes: bool },
}

/// Ce qui empêche la commande.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    /// La ligne ne se lit pas.
    #[error("usage : svarog-mcp extension {USAGE} ({0})")]
    Usage(String),
    /// Le service a refusé.
    #[error("{0}")]
    Install(#[from] InstallError),
    /// Un nom pris, sans `--replace`.
    #[error("« {name} » est déjà installée ({version}) : relance avec --replace pour la remplacer")]
    Taken { name: String, version: String },
    /// La confirmation de `remove` n'a pas été donnée.
    #[error("rien n'est retiré")]
    Declined,
    /// Le fichier de la confiance ou la sortie ne s'écrivent pas.
    #[error("{} : {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

const USAGE: &str = "install <dossier|archive|adresse|paquet> [--replace] | list | catalogue \
                     | update <nom> | remove <nom> [--yes] | new <nom>";

impl Error {
    /// Vrai si l'erreur se corrige sur la ligne de commande : code 2,
    /// comme pour `new`.
    pub(crate) const fn usage(&self) -> bool {
        matches!(
            self,
            Self::Usage(_)
                | Self::Install(
                    InstallError::Address(_)
                        | InstallError::Source(_)
                        | InstallError::Unknown(_)
                        | InstallError::Package(PackageError::Unknown(_))
                )
        )
    }
}

impl Manage {
    /// Ce que demandent `args`, ce qui suit `extension`.
    ///
    /// # Errors
    ///
    /// [`Error::Usage`] pour une sous-commande inconnue, un argument qui
    /// manque ou un drapeau inconnu.
    pub(crate) fn parse(args: &[OsString]) -> Result<Self, Error> {
        let words: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let (named, flags): (Vec<&String>, Vec<&String>) = words
            .iter()
            .skip(1)
            .partition(|word| !word.starts_with("--"));
        let flag = |name: &str| flags.iter().any(|flag| *flag == name);
        let known = ["--replace", "--yes"];
        if let Some(unknown) = flags.iter().find(|flag| !known.contains(&flag.as_str())) {
            return Err(Error::Usage(format!("drapeau inconnu « {unknown} »")));
        }
        let one = || match named.as_slice() {
            [only] => Ok((*only).clone()),
            [] => Err(Error::Usage("argument absent".into())),
            _ => Err(Error::Usage("un seul argument".into())),
        };
        match words.first().map(String::as_str) {
            Some("install") => Ok(Self::Install {
                source: one()?,
                replace: flag("--replace"),
            }),
            Some("list") if named.is_empty() => Ok(Self::List),
            Some("catalogue") if named.is_empty() => Ok(Self::Catalogue),
            Some("update") => Ok(Self::Update(one()?)),
            Some("remove") => Ok(Self::Remove {
                name: one()?,
                yes: flag("--yes"),
            }),
            Some(other) => Err(Error::Usage(format!("« {other} » inconnue"))),
            None => Err(Error::Usage("sous-commande absente".into())),
        }
    }
}

/// Le dossier des extensions, le fichier de leur confiance, et de quoi y
/// installer.
pub(crate) struct Shelf {
    pub root: PathBuf,
    pub trust: PathBuf,
    pub installer: Installer,
}

impl Manage {
    /// La commande menée sur `place`, ce qu'elle dit écrit dans `out` ;
    /// `input` répond à la confirmation de `remove`.
    ///
    /// # Errors
    ///
    /// [`Error`] dit ce qui a manqué.
    pub(crate) fn run(
        &self,
        place: &Shelf,
        out: &mut dyn Write,
        input: &mut dyn BufRead,
    ) -> Result<(), Error> {
        let said = match self {
            Self::Install { source, replace } => install(place, source, *replace)?,
            Self::List => report::list(&scan(&place.root), &read_trust(&place.trust), &place.root),
            Self::Catalogue => {
                let index = place
                    .installer
                    .packages()
                    .read()
                    .map_err(InstallError::from)?;
                report::catalogue(&index, &scan(&place.root))
            }
            Self::Update(name) => {
                let updated = place.installer.update(name)?;
                report::updated(&updated, &read_trust(&place.trust))
            }
            Self::Remove { name, yes } => {
                if !yes && !confirmed(name, out, input)? {
                    return Err(Error::Declined);
                }
                forget(place, name)?;
                let dir = place.installer.remove(name)?;
                report::removed(name, &dir)
            }
        };
        out.write_all(said.as_bytes()).map_err(|source| Error::Io {
            path: PathBuf::from("<stdout>"),
            source,
        })
    }
}

/// Installe ce que nomme `source`, un paquet du catalogue compris, puis oublie la confiance du nom : l'extension arrive
/// désactivée.
fn install(shelf: &Shelf, source: &str, replace: bool) -> Result<String, Error> {
    let parsed = shelf.installer.resolve(source)?;
    let installed = shelf
        .installer
        .install(&parsed, replace)
        .map_err(|error| match error {
            InstallError::Exists { name, version } => Error::Taken { name, version },
            other => Error::Install(other),
        })?;
    forget(shelf, &installed.manifest.name)?;
    Ok(report::installed(&installed))
}

/// Vrai si l'utilisateur répond oui à la question de `remove`.
fn confirmed(name: &str, out: &mut dyn Write, input: &mut dyn BufRead) -> Result<bool, Error> {
    let io = |source| Error::Io {
        path: PathBuf::from("<terminal>"),
        source,
    };
    write!(
        out,
        "Désinstaller « {name} » et effacer son dossier ? [o/N] "
    )
    .map_err(io)?;
    out.flush().map_err(io)?;
    let mut answer = String::new();
    input.read_line(&mut answer).map_err(io)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "o" | "oui"))
}

/// La confiance, telle que le fichier la garde ; aucune sans fichier.
fn read_trust(path: &Path) -> Trust {
    fs::read(path).map_or_else(|_| Trust::default(), |bytes| Trust::read(&bytes))
}

/// Oublie la confiance donnée à `name`. Le fichier n'est réécrit que s'il
/// existe : sans lui, rien n'était activé, et c'est la fenêtre qui le crée
/// lisible de son seul propriétaire.
fn forget(shelf: &Shelf, name: &str) -> Result<(), Error> {
    if !shelf.trust.is_file() {
        return Ok(());
    }
    let mut trust = read_trust(&shelf.trust);
    let found: Option<Found> = scan(&shelf.root).into_iter().find(|f| f.folder == name);
    let Some(found) = found else {
        return Ok(());
    };
    trust.set(&found, false);
    let io = |source| Error::Io {
        path: shelf.trust.clone(),
        source,
    };
    let bytes = trust.write().map_err(|error| io(io::Error::other(error)))?;
    // Réécrire le fichier en place garde ses droits, 600 sous Unix.
    fs::write(&shelf.trust, bytes).map_err(io)
}

#[cfg(test)]
mod tests;
