//! Installer, mettre à jour et retirer une extension (SV-511) : depuis un
//! dossier, une archive, un dépôt Git ou un exemple livré, dans le dossier
//! des extensions. Réglages et `svarog-mcp extension` passent tous deux
//! par ici.
//!
//! **Tout se prépare à côté, puis entre d'un coup** : la source est copiée,
//! extraite ou clonée dans un dossier caché du dossier des extensions, son
//! manifeste y est jugé comme Réglages le jugera, et seulement alors le
//! dossier prend son nom. Une installation refusée ne laisse rien ; une
//! extension en place n'est remplacée que si on l'a demandé.
//!
//! **Installer n'active pas** : l'activation reste le geste de Réglages
//! (ADR 0019), et c'est à l'appelant d'oublier la confiance donnée à une
//! extension qu'il remplace.

mod archive;
mod budget;
mod error;
mod examples;
mod git;
mod origin;
mod source;
mod tree;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

pub use budget::{LIMITS, Limits};
pub use error::InstallError;
pub use examples::{EXAMPLES, Example, example};
pub use git::{Fetch, Git};
#[cfg(test)]
pub(crate) use origin::ORIGIN;
pub use origin::Origin;
pub use source::Source;

use super::catalog::{self, MANIFEST};
use super::manifest::{Manifest, ManifestError};
use budget::Budget;
use tree::Scratch;

/// Ce qui installe dans un dossier d'extensions.
#[derive(Clone)]
pub struct Installer {
    root: PathBuf,
    fetch: Arc<dyn Fetch>,
    pub(crate) limits: Limits,
}

impl std::fmt::Debug for Installer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Installer")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

/// Une extension qui vient d'entrer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    /// Son manifeste, jugé.
    pub manifest: Manifest,
    /// Son dossier.
    pub dir: PathBuf,
    /// Vrai si elle en remplace une du même nom.
    pub replaced: bool,
}

impl Installer {
    /// Ce qui installe dans `root`, qu'il crée s'il manque, et clone par
    /// `fetch`.
    #[must_use]
    pub fn new(root: PathBuf, fetch: Arc<dyn Fetch>) -> Self {
        Self {
            root,
            fetch,
            limits: LIMITS,
        }
    }

    /// Installe ce que `source` porte ; `replace` permet de remplacer une
    /// extension du même nom.
    ///
    /// # Errors
    ///
    /// [`InstallError`] dit ce qui a manqué ; rien n'est alors écrit sous
    /// le nom de l'extension.
    pub fn install(&self, source: &Source, replace: bool) -> Result<Installed, InstallError> {
        fs::create_dir_all(&self.root).map_err(InstallError::io(&self.root))?;
        let scratch = Scratch::new(&self.root, "installation")?;
        let tree = scratch.0.join("arbre");
        self.fill(source, &tree)?;
        let top = top(&tree)?;
        let manifest = judged(&top)?;
        let dest = self.root.join(&manifest.name);
        if dest.exists() && !replace {
            return Err(self.exists(&manifest.name));
        }
        Origin::of(source).write(&top)?;
        let replaced = swap(&top, &dest, &scratch.0)?;
        Ok(Installed {
            manifest,
            dir: dest,
            replaced,
        })
    }

    /// Met à jour l'extension `name` : `git pull --ff-only` si elle vient
    /// d'un dépôt, sinon une réinstallation depuis sa source enregistrée.
    ///
    /// # Errors
    ///
    /// [`InstallError::Unknown`] sans extension de ce nom,
    /// [`InstallError::NoOrigin`] sans provenance, puis ce que
    /// l'installation ou git rendent.
    pub fn update(&self, name: &str) -> Result<Installed, InstallError> {
        let dir = self.folder(name)?;
        let origin = Origin::read(&dir).ok_or_else(|| InstallError::NoOrigin(name.to_owned()))?;
        if !matches!(origin, Origin::Git(_)) {
            return self.install(&origin.source(), true);
        }
        self.fetch.pull(&dir)?;
        Ok(Installed {
            manifest: judged(&dir)?,
            dir,
            replaced: true,
        })
    }

    /// Retire l'extension `name`, son dossier effacé ; à l'appelant d'avoir
    /// arrêté son processus.
    ///
    /// # Errors
    ///
    /// [`InstallError::Unknown`] sans extension de ce nom, ou l'erreur de
    /// l'effacement.
    pub fn remove(&self, name: &str) -> Result<PathBuf, InstallError> {
        let dir = self.folder(name)?;
        fs::remove_dir_all(&dir).map_err(InstallError::io(&dir))?;
        Ok(dir)
    }

    /// Le dossier de l'extension `name`, si le nom en est un et qu'il
    /// existe : un nom tapé ne remonte jamais hors du dossier.
    fn folder(&self, name: &str) -> Result<PathBuf, InstallError> {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let dir = self.root.join(name);
        if name.is_empty() || !name.chars().all(allowed) || !dir.is_dir() {
            return Err(InstallError::Unknown(name.to_owned()));
        }
        Ok(dir)
    }

    /// Le refus de remplacer `name`, avec la version en place.
    fn exists(&self, name: &str) -> InstallError {
        let found = catalog::read(&self.root.join(name), name);
        let version = found
            .manifest
            .map_or_else(|_| "refusée".to_owned(), |m| m.version);
        InstallError::Exists {
            name: name.to_owned(),
            version,
        }
    }

    /// `tree` rempli de ce que `source` porte, dans les bornes.
    fn fill(&self, source: &Source, tree: &Path) -> Result<(), InstallError> {
        let mut budget = Budget::new(self.limits);
        match source {
            Source::Folder(from) => tree::copy(from, tree, &mut budget),
            Source::Archive(path) => archive::unpack(path, Source::zipped(path), tree, &mut budget),
            Source::Git(address) => {
                self.fetch.clone_repository(address, tree)?;
                tree::measure(tree, &mut budget)
            }
            Source::Example(name) => {
                let example = example(name).ok_or_else(|| InstallError::Unknown(name.clone()))?;
                for (path, bytes) in example.files {
                    budget.write(&mut &bytes[..], &tree.join(path))?;
                }
                Ok(())
            }
        }
    }
}

/// Le dossier qui porte le manifeste : `tree` lui-même, ou son seul
/// dossier, comme une archive faite d'un dossier compressé.
fn top(tree: &Path) -> Result<PathBuf, InstallError> {
    if tree.join(MANIFEST).is_file() {
        return Ok(tree.to_path_buf());
    }
    let entries: Vec<PathBuf> = fs::read_dir(tree)
        .map_err(InstallError::io(tree))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    match entries.as_slice() {
        [only] if only.join(MANIFEST).is_file() => Ok(only.clone()),
        _ => Err(InstallError::Missing),
    }
}

/// Le manifeste de `dir`, jugé sous le nom qu'il porte : le dossier
/// prendra ce nom.
fn judged(dir: &Path) -> Result<Manifest, InstallError> {
    #[derive(Deserialize)]
    struct Named {
        name: String,
    }
    let bytes = catalog::bytes(&dir.join(MANIFEST))
        .map_err(|reason| InstallError::Manifest(ManifestError::Syntax(reason)))?;
    let text = String::from_utf8_lossy(&bytes);
    let named: Named = toml::from_str(&text).map_err(|error| {
        InstallError::Manifest(ManifestError::Syntax(error.message().to_owned()))
    })?;
    catalog::read(dir, &named.name)
        .manifest
        .map_err(InstallError::Manifest)
}

/// `top` mis à la place de `dest`, l'ancien effacé après coup ; vrai s'il
/// y en avait un. L'ancien passe d'abord par `scratch` : si le second
/// renommage échoue, il reprend sa place.
fn swap(top: &Path, dest: &Path, scratch: &Path) -> Result<bool, InstallError> {
    let replaced = dest.exists();
    let old = scratch.join("ancien");
    if replaced {
        fs::rename(dest, &old).map_err(InstallError::io(dest))?;
    }
    if let Err(error) = fs::rename(top, dest) {
        if replaced {
            // Remettre l'ancien est le mieux qu'on puisse faire ; s'il ne
            // revient pas, l'erreur rendue est celle du nouveau.
            let _ = fs::rename(&old, dest);
        }
        return Err(InstallError::io(dest)(error));
    }
    Ok(replaced)
}
