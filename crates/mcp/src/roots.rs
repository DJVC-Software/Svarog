//! Les racines autorisées : sous quels répertoires le serveur accepte
//! d'ouvrir et d'écrire (docs/INGENIERIE.md § 7).
//!
//! Elles sont déclarées au démarrage, par `--root <dir>` répété, et le
//! répertoire courant à défaut. Chacune est **canonicalisée une fois**, ici,
//! et gardée sous cette forme : mesuré sur ce poste, `fs::canonicalize` rend
//! un chemin verbatim (`\\?\C:\…`), dont le composant de préfixe est
//! `VerbatimDisk` là où une racine brute porte `Disk` — et `Path::starts_with`
//! compare les préfixes comme les autres composants. Une racine laissée
//! brute ne préfixerait donc **aucun** chemin canonicalisé, et le serveur
//! refuserait tout sans qu'aucun test d'évasion ne le voie. Canonicaliser des
//! deux côtés ramène de plus la casse à celle du disque, que `starts_with`
//! compare, lui, à l'octet près sur un composant `Normal`.
//!
//! Une racine qui ne se résout pas ou qui n'est pas un répertoire arrête le
//! démarrage : une racine qui n'existe pas ne borne rien, et le serveur
//! servirait alors une borne que l'opérateur croit posée.
//!
//! **Ce que les racines ne bornent pas** est écrit dans `tools/paths.rs` :
//! elles jugent les chemins que l'agent donne et ceux qu'un fichier de
//! projet relu nomme (`PathGuard`, SV-164), et rien d'autre — ni le cache,
//! ni le répertoire provisoire d'un rendu, ni les binaires ffmpeg, qui sont
//! des chemins du serveur.
//!
//! La résolution d'un chemin brut avant comparaison est dans le
//! sous-module `resolve` ; `Roots::admits` est la porte qui la joint à la
//! comparaison de préfixe, et le seul jugement que le reste du serveur
//! appelle pour **lire**.
//!
//! **Le dossier provisoire n'admet que des sorties** (SV-491). Un agent
//! écrit ses images et rendus d'essai dans le dossier provisoire du
//! système, que le binaire passe par [`Roots::with_scratch`]
//! (`std::env::temp_dir()`, donc `TMPDIR` sous Unix). `Roots::admits_output`
//! l'accepte en plus des racines, avec la même résolution : un lien ou un
//! `..` qui en sort est jugé sur sa cible, et refusé. `admits` ne le
//! regarde jamais : un fichier du dossier provisoire hors racine ne se lit
//! pas, ne s'importe pas, et un fichier de projet ne peut pas le nommer.
//! Le dossier provisoire est partagé entre utilisateurs du poste : y
//! importer ce qu'un autre a pu poser serait ouvrir la lecture à tous.

use std::fs;
use std::path::{Path, PathBuf};

use self::resolve::resolve;

mod resolve;
#[cfg(test)]
mod tests;

/// Les racines sous lesquelles le serveur accepte un chemin, canonicalisées.
#[derive(Debug, Clone)]
pub struct Roots {
    roots: Vec<PathBuf>,
    /// Le dossier provisoire, canonicalisé, où seules les sorties vont.
    scratch: Option<PathBuf>,
}

/// Une racine déclarée que le serveur ne peut pas poser.
#[derive(Debug, thiserror::Error)]
pub enum RootsError {
    /// La racine ne se résout pas : absente, ou inaccessible.
    #[error("racine « {} » : {source}", dir.display())]
    Unresolvable {
        /// La racine telle que la ligne de commande l'a écrite.
        dir: PathBuf,
        /// Ce que le système en dit.
        source: std::io::Error,
    },
    /// La racine existe mais n'est pas un répertoire.
    ///
    /// `fs::canonicalize` réussit sur un fichier : seul `is_dir` l'arrête, et
    /// une racine-fichier ne pourrait contenir aucun chemin.
    #[error("racine « {} » : un répertoire est attendu", dir.display())]
    NotADirectory {
        /// La racine telle que la ligne de commande l'a écrite.
        dir: PathBuf,
    },
}

impl Roots {
    /// Les racines que `dirs` déclare, canonicalisées ; `dirs` vide prend le
    /// répertoire courant.
    ///
    /// # Errors
    ///
    /// [`RootsError`] dès la première racine qui ne se résout pas ou qui
    /// n'est pas un répertoire : le serveur ne démarre pas sur une borne
    /// qu'il ne peut pas tenir.
    pub fn declare(dirs: &[PathBuf]) -> Result<Self, RootsError> {
        let current = if dirs.is_empty() {
            vec![current_dir()?]
        } else {
            Vec::new()
        };
        let declared = if dirs.is_empty() { &current } else { dirs };
        let mut roots = Vec::with_capacity(declared.len());
        for dir in declared {
            roots.push(directory(dir)?);
        }
        Ok(Self {
            roots,
            scratch: None,
        })
    }

    /// Les mêmes racines, et `dir` comme dossier provisoire des sorties.
    ///
    /// Un dossier qui ne se résout pas, n'est pas un répertoire ou est la
    /// racine du système de fichiers n'est pas posé, et le serveur démarre
    /// sans : il manque une commodité, pas une borne. `TMPDIR=/`
    /// ouvrirait sinon l'écriture partout. Le journal de démarrage dit
    /// ce qui a été posé ([`Roots::scratch`]) : il n'existe pas encore ici.
    #[must_use]
    pub fn with_scratch(mut self, dir: &Path) -> Self {
        self.scratch = fs::canonicalize(dir)
            .ok()
            .filter(|resolved| resolved.is_dir() && resolved.parent().is_some());
        self
    }

    /// Le dossier provisoire tel qu'il borne, pour le journal de démarrage.
    #[must_use]
    pub fn scratch(&self) -> Option<&Path> {
        self.scratch.as_deref()
    }

    /// Vrai si `resolved` — déjà canonicalisé — est **strictement** sous une
    /// racine.
    ///
    /// Strictement : la racine elle-même n'est pas un chemin de fichier
    /// valide. Mesuré, `« <racine>.lock ».starts_with(« <racine> »)` est
    /// faux — `starts_with` compare des composants, pas des octets —, si
    /// bien qu'un `project_new` sur la racine poserait son verrou, sa
    /// sauvegarde de secours et son fichier provisoire **hors** de toute
    /// racine.
    pub(crate) fn contains(&self, resolved: &Path) -> bool {
        self.roots
            .iter()
            .any(|root| resolved.starts_with(root) && resolved != root)
    }

    /// Vrai si `raw`, résolu, tombe strictement sous une racine.
    ///
    /// La seule porte : un chemin brut — celui que l'agent écrit comme
    /// celui qu'un fichier de projet nomme — ne se compare jamais aux
    /// racines sans passer par [`resolve`], qui les met à la même forme.
    pub(crate) fn admits(&self, raw: &Path) -> bool {
        resolve(raw).is_some_and(|resolved| self.contains(&resolved))
    }

    /// Vrai si `raw`, résolu, tombe strictement sous une racine ou sous le
    /// dossier provisoire : la porte des seules **sorties**.
    pub(crate) fn admits_output(&self, raw: &Path) -> bool {
        resolve(raw).is_some_and(|resolved| {
            self.contains(&resolved)
                || self
                    .scratch
                    .as_ref()
                    .is_some_and(|dir| resolved.starts_with(dir) && resolved != *dir)
        })
    }

    /// `raw`, résolu, écrit depuis la racine qui le contient ; `None` s'il
    /// ne tombe strictement sous aucune.
    ///
    /// La forme qu'un chemin **rendu** prend (ADR 0007) : ni la racine,
    /// qu'aucune réponse ne nomme, ni la forme canonique, verbatim sous
    /// Windows. Deux racines emboîtées le contiennent toutes deux : la plus
    /// profonde l'emporte, pour que la forme rendue ne dépende pas de
    /// l'ordre des `--root`.
    pub(crate) fn relative(&self, raw: &Path) -> Option<PathBuf> {
        let resolved = resolve(raw)?;
        self.roots
            .iter()
            .filter(|root| resolved.starts_with(root) && resolved != **root)
            .max_by_key(|root| root.components().count())
            .and_then(|root| resolved.strip_prefix(root).ok())
            .map(Path::to_path_buf)
    }

    /// Les racines telles qu'elles bornent vraiment — après résolution des
    /// points d'analyse, donc pas toujours ce que l'opérateur a écrit.
    ///
    /// Le journal de démarrage en est le seul lecteur : aucune réponse
    /// d'outil ne nomme une racine.
    #[must_use]
    pub fn declared(&self) -> &[PathBuf] {
        &self.roots
    }
}

/// Les racines bornent aussi ce qu'un fichier de projet relu nomme
/// (SV-164) : le port est déclaré par `svarog_project`, qui l'exige, et
/// c'est le serveur MCP qui l'implémente, parce que c'est lui qui a des
/// racines.
impl svarog_project::PathGuard for Roots {
    fn allows(&self, path: &Path) -> bool {
        self.admits(path)
    }
}

/// Le répertoire courant, sous le nom qu'un refus lui donnerait.
fn current_dir() -> Result<PathBuf, RootsError> {
    std::env::current_dir().map_err(|source| RootsError::Unresolvable {
        dir: PathBuf::from("."),
        source,
    })
}

/// La forme canonique de `dir`, si c'est bien un répertoire.
fn directory(dir: &Path) -> Result<PathBuf, RootsError> {
    let resolved = fs::canonicalize(dir).map_err(|source| RootsError::Unresolvable {
        dir: dir.to_path_buf(),
        source,
    })?;
    if !resolved.is_dir() {
        return Err(RootsError::NotADirectory {
            dir: dir.to_path_buf(),
        });
    }
    Ok(resolved)
}
