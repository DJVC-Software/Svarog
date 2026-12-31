//! Ce que la garde accepte, ce qu'elle refuse, et ce que son refus ne dit
//! pas.
//!
//! Le découpage suit les responsabilités, pas un quota : [`criteria`] tient
//! les trois critères d'acceptation du ticket, [`forms`] les formes qu'un
//! chemin peut prendre et ce que la garde en fait, [`secrecy`] ce qu'un
//! refus laisse voir, [`scratch`] le dossier provisoire des sorties
//! (SV-491). Le terrain d'épreuve, [`Ground`], est commun aux
//! quatre.
//!
//! Les chemins d'évasion sont bâtis sur un arbre réel : une racine, un
//! répertoire voisin hors racine avec un fichier qui **existe**, et un lien
//! de l'un vers l'autre. Un chemin d'évasion qui ne désignerait rien
//! passerait pour la bonne raison sans éprouver la comparaison de préfixe.
//!
//! **Le lien symbolique n'est pas créable sur ce poste** : mesuré,
//! `symlink_dir` rend `os error 1314` (« A required privilege is not held
//! by the client »), sans mode développeur ni élévation. Une jonction NTFS
//! (`mklink /J`) se crée sans privilège et `fs::canonicalize` la résout de
//! la même façon — c'est elle qui tient le critère sur ce poste, et le test
//! échoue bruyamment si ni l'une ni l'autre ne se crée : un test sauté est
//! un test qui ne peut pas échouer. [`link_to`] rend **lequel des deux** a
//! été posé, et le test l'affirme : une suite verte ne doit pas laisser
//! croire qu'un lien symbolique a été éprouvé là où seule une jonction l'a
//! été. `mklink` est une commande interne de `cmd`, la seule porte vers une
//! jonction hors FFI ; ses arguments sont passés en tableau, jamais
//! interpolés.
//!
//! **Le lien pendant, lui, s'éprouve sous ses deux formes**, chacune par
//! son test : le refus ne tient que si la garde reconnaît un point
//! d'analyse irrésolu, quel qu'il soit. Le runner Windows de la CI
//! publique accorde le lien symbolique : le test unique qui affirmait
//! « jonction » y tombait avant d'avoir rien jugé, et sur un poste sans
//! le privilège il n'éprouvait que la jonction (SV-517).
//!
//! **Deux tests de ce module dépendent du poste**, et la dépendance est
//! écrite là où elle est :
//! `criteria::a_unc_path_under_a_declared_root_is_accepted` exige que le
//! partage administratif `\\localhost\C$` réponde — service SMB actif,
//! compte disposant du partage, filtrage de jeton UAC distant inactif. Son
//! jumeau « un chemin UNC hors racine est refusé » ne dépend de rien.
//! `criteria::a_dangling_symlink_under_a_root_is_refused_and_nothing_is_written_through_it`
//! exige sous Windows le privilège du lien symbolique (mode développeur ou
//! élévation) ; ailleurs, il ne dépend de rien.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::testing::{TestResult, Workspace};

mod criteria;
mod forms;
mod scratch;
mod secrecy;

/// Ce qu'un point d'analyse posé par [`link_to`] s'est trouvé être.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tools) enum Reparse {
    /// Un vrai lien symbolique de répertoire.
    Symlink,
    /// Une jonction NTFS, faute du privilège qu'exige le lien symbolique.
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "une jonction ne se pose que sous Windows")
    )]
    Junction,
}

/// L'arbre d'épreuve : une racine déclarée, et un voisin hors d'elle.
pub(super) struct Ground {
    _workspace: Workspace,
    pub(super) racine: PathBuf,
    pub(super) dehors: PathBuf,
    pub(super) roots: Roots,
}

impl Ground {
    pub(super) fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let workspace = Workspace::new()?;
        let racine = workspace.path().join("racine");
        let dehors = workspace.path().join("dehors");
        fs::create_dir_all(racine.join("sous"))?;
        fs::create_dir_all(&dehors)?;
        fs::write(racine.join("dedans.txt"), b"dedans")?;
        fs::write(dehors.join("réel.txt"), "réel")?;
        let roots = Roots::declare(std::slice::from_ref(&racine))?;
        Ok(Self {
            _workspace: workspace,
            racine,
            dehors,
            roots,
        })
    }

    /// Le verdict de la garde sur `path`, sous le nom `"path"`.
    pub(super) fn judge(&self, path: &Path) -> Result<CheckedPath, ToolError> {
        self.judge_written(&path.to_string_lossy())
    }

    /// Le verdict de la garde sur le texte `written`, tel quel.
    ///
    /// La porte des formes que `Path::join` ne sait pas construire : une
    /// forme relative littérale, la chaîne vide, un chemin relatif au
    /// lecteur.
    pub(super) fn judge_written(&self, written: &str) -> Result<CheckedPath, ToolError> {
        checked(&ToolPath(written.to_owned()), &self.roots, "path")
    }

    /// Le refus que `path` reçoit.
    pub(super) fn refusal(&self, path: &Path) -> Result<ToolError, Box<dyn std::error::Error>> {
        self.refusal_written(&path.to_string_lossy())
    }

    /// Le refus que le texte `written` reçoit.
    pub(super) fn refusal_written(
        &self,
        written: &str,
    ) -> Result<ToolError, Box<dyn std::error::Error>> {
        match self.judge_written(written) {
            Err(refused) => Ok(refused),
            Ok(accepted) => {
                Err(format!("chemin accepté : {}", accepted.as_path().display()).into())
            }
        }
    }
}

/// Un lien de répertoire de `link` vers `target`, par le moyen que le poste
/// accorde, et **lequel** des deux a été posé.
#[cfg(windows)]
pub(in crate::tools) fn link_to(target: &Path, link: &Path) -> Result<Reparse, String> {
    let Err(privilege) = symlink_to(target, link) else {
        return Ok(Reparse::Symlink);
    };
    junction_to(target, link)
        .map(|()| Reparse::Junction)
        .map_err(|junction| {
            format!(
                "ni lien symbolique ({privilege}) ni jonction ({junction}) : le cas « lien vers l'extérieur » n'est pas éprouvé"
            )
        })
}

#[cfg(not(windows))]
pub(in crate::tools) fn link_to(target: &Path, link: &Path) -> Result<Reparse, String> {
    symlink_to(target, link).map(|()| Reparse::Symlink)
}

/// Un vrai lien symbolique de répertoire, de `link` vers `target`, que
/// `target` existe ou non.
#[cfg(windows)]
fn symlink_to(target: &Path, link: &Path) -> Result<(), String> {
    std::os::windows::fs::symlink_dir(target, link).map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn symlink_to(target: &Path, link: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(target, link).map_err(|error| error.to_string())
}

/// Une jonction NTFS de `link` vers `target`, que `target` existe ou non.
#[cfg(windows)]
fn junction_to(target: &Path, link: &Path) -> Result<(), String> {
    let junction = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .map_err(|error| error.to_string())?;
    if junction.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&junction.stderr).trim().to_owned())
}
