//! Un fichier du paquet (SV-541) : ce qu'un paramètre `file` propose, un
//! modèle de `RNNoise` par exemple, que Svarog résout lui-même dans le
//! dossier de l'extension.
//!
//! **Jamais un chemin libre.** Le manifeste écrit un chemin relatif, fait
//! de segments `[a-z0-9._-]` qui ne commencent pas par un point : ni
//! `..`, ni racine, ni lecteur `C:`, ni barre oblique inverse. Le clip ne
//! garde que l'identifiant du choix. Le chemin se résout à la lecture du
//! dossier de l'extension ([`EffectDef::rooted`]), dossier et cible mis
//! sous forme canonique : une cible qui en sort, par un lien symbolique
//! par exemple, refuse le manifeste entier. Un effet jamais résolu (un
//! livre rempli à la main) n'est pas rendu (`values.rs`).

use std::fs;
use std::path::Path;

use svarog_timeline::EffectToken;

use super::definition::EffectDef;
use super::param::Shape;

/// Le plus long chemin admis.
const PATH_MAX: usize = 200;
/// Le plus de segments admis.
const SEGMENTS_MAX: usize = 8;

/// Un fichier que propose un paramètre `file`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChoice {
    /// Ce que le projet garde.
    pub id: EffectToken,
    /// Ce que la liste montre.
    pub title: String,
    /// Le chemin relatif au dossier de l'extension, tel qu'écrit.
    pub path: String,
    /// Le chemin absolu résolu, ce que le filtre reçoit ; `None` tant que
    /// l'effet n'a pas été lu dans son dossier.
    pub(super) resolved: Option<String>,
}

impl FileChoice {
    /// Le chemin absolu résolu dans le dossier de l'extension ; `None`
    /// tant que l'effet n'y a pas été lu.
    #[must_use]
    pub fn resolved(&self) -> Option<&str> {
        self.resolved.as_deref()
    }
}

/// Pourquoi un fichier du paquet est refusé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileError {
    /// Le dossier de l'extension ne se résout pas.
    #[error("dossier de l'extension illisible")]
    Root,
    /// La cible sort du dossier de l'extension.
    #[error("fichier « {0} » : hors du dossier de l'extension")]
    Outside(String),
    /// La cible manque, ou n'est pas un fichier ordinaire.
    #[error("fichier « {0} » : absent du paquet, ou pas un fichier")]
    Missing(String),
}

/// Vrai si `path` est un chemin relatif du paquet : des segments
/// `[a-z0-9._-]` séparés par `/`, aucun vide ni commençant par un point.
pub(super) fn shaped(path: &str) -> bool {
    let segment = |part: &str| {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c);
        !part.is_empty() && !part.starts_with('.') && part.chars().all(allowed)
    };
    path.len() <= PATH_MAX
        && path.split('/').count() <= SEGMENTS_MAX
        && path.split('/').all(segment)
}

impl EffectDef {
    /// L'effet dont chaque fichier du paquet est résolu sous `root`, le
    /// dossier de son extension.
    ///
    /// # Errors
    ///
    /// [`FileError`] pour le premier fichier absent, qui n'est pas un
    /// fichier ordinaire, ou dont la cible canonique sort de `root`.
    pub fn rooted(mut self, root: &Path) -> Result<Self, FileError> {
        let files = self
            .params
            .iter_mut()
            .filter_map(|param| match &mut param.shape {
                Shape::File { options, .. } => Some(options),
                _ => None,
            });
        let mut pending = files.flatten().peekable();
        if pending.peek().is_none() {
            return Ok(self);
        }
        let root = fs::canonicalize(root).map_err(|_| FileError::Root)?;
        for choice in pending {
            choice.resolved = Some(resolved(&root, &choice.path)?);
        }
        Ok(self)
    }
}

/// Le chemin absolu de `path` sous `root`, déjà canonique.
fn resolved(root: &Path, path: &str) -> Result<String, FileError> {
    let missing = || FileError::Missing(path.to_owned());
    let target = fs::canonicalize(root.join(path)).map_err(|_| missing())?;
    if !target.starts_with(root) {
        return Err(FileError::Outside(path.to_owned()));
    }
    if !fs::metadata(&target).map_err(|_| missing())?.is_file() {
        return Err(missing());
    }
    target.into_os_string().into_string().map_err(|_| missing())
}

#[cfg(test)]
mod tests;
