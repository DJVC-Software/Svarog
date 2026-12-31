//! La bibliothèque de bruitages (SV-476) : un dossier par nom, plusieurs
//! variantes par dossier, dont la première génération est calculée par le
//! moteur, jamais livrée ni téléchargée.
//!
//! **Le format du dossier** (`docs/mcp/bruitages.md` le détaille pour qui
//! y range des sons, l'utilisateur ou un fournisseur de génération) :
//!
//! ```text
//! Bruitages/
//!   .svarog-bruitages     la version de la génération qui a rempli le dossier
//!   whoosh/
//!     whoosh-1.wav …      les variantes générées, numérotées
//!     vent-du-nord.flac   un son déposé : une variante de plus
//!   claquement/           un dossier neuf : un nom de plus
//! ```
//!
//! Les variantes d'un nom sont ses fichiers audio, les générés d'abord par
//! leur numéro, puis les autres par ordre alphabétique : un son déposé ne
//! décale jamais le rang d'une variante générée. Un fichier audio posé à
//! la racine est un nom à lui, son nom de fichier sans `-<chiffres>`.
//!
//! **Synthétisé en Rust, pas par ffmpeg.** Les filtres de ffmpeg changent
//! d'une version à l'autre, et `aevalsrc` n'offre ni état ni filtre balayé
//! échantillon par échantillon : les octets d'une génération dépendraient
//! du ffmpeg du poste. Ici, les mêmes recettes rendent les mêmes octets,
//! sans processus, en quelques dizaines de millisecondes.
//!
//! **Rempli une fois, sans rien écraser.** [`fill`] écrit les variantes
//! qui manquent, chacune sous un nom caché puis renommée une fois entière,
//! et laisse la version dans `.svarog-bruitages` : tant qu'elle est la
//! même, le dossier n'est plus touché, et une variante que l'utilisateur a
//! retirée ne revient pas.
//!
//! **De vrais sons s'y rangent aussi** (SV-489) : [`shelve`] fait de
//! chaque son d'un dossier une variante d'un nom, silences de bord coupés
//! et crête à -1 dBFS, sans toucher au dossier source (`shelve.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::Error;

use self::recipes::{RECIPES, VARIANTS};

pub use self::shelve::{Declined, ShelfReport, Shelved, Shelving, shelve, sources, valid_name};

mod clean;
mod decode;
mod dsp;
mod finish;
mod layout;
mod recipes;
mod shelve;
#[cfg(test)]
mod tests;
mod wav;

/// Le fichier qui dit quelle génération a rempli le dossier.
const MARK: &str = ".svarog-bruitages";

/// La version des recettes : la changer regénère, au prochain usage, les
/// variantes qui manquent, sans toucher aux fichiers déjà là.
const VERSION: &str = "1";

/// Un nom de la bibliothèque et ses variantes, dans l'ordre où `variant`
/// les compte à partir de 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    /// Le nom, celui du dossier : `whoosh`.
    pub name: String,
    /// Les fichiers, générés d'abord, puis déposés.
    pub variants: Vec<PathBuf>,
}

/// Remplit `dir` des bruitages générés qui y manquent, s'il ne l'a pas
/// déjà été par cette version des recettes.
///
/// # Errors
///
/// [`Error::Unwritable`] si un dossier, une variante ou la marque ne
/// s'écrit pas.
pub fn fill(dir: &Path) -> Result<(), Error> {
    let mark = dir.join(MARK);
    if fs::read_to_string(&mark).is_ok_and(|found| found.trim() == VERSION) {
        return Ok(());
    }
    for recipe in &RECIPES {
        let folder = dir.join(recipe.name);
        fs::create_dir_all(&folder).map_err(unwritable(&folder))?;
        for rank in 1..=VARIANTS {
            let target = folder.join(format!("{}-{rank}.wav", recipe.name));
            if !target.exists() {
                written(&target, &wav::encoded(&recipe.render(rank)))?;
            }
        }
    }
    written(&mark, format!("{VERSION}\n").as_bytes())
}

/// Les noms de `dir` et leurs variantes, triés par nom ; aucun pour un
/// dossier absent.
///
/// # Errors
///
/// [`Error::Unreadable`] si le dossier existe mais ne se lit pas.
pub fn catalog(dir: &Path) -> Result<Vec<Sound>, Error> {
    layout::sounds(dir)
}

/// Les octets de la variante `rank` du bruitage généré `name`, tels que
/// [`fill`] les écrit ; `None` pour un nom qu'aucune recette ne porte.
#[must_use]
pub fn generated(name: &str, rank: u32) -> Option<Vec<u8>> {
    let recipe = RECIPES.iter().find(|recipe| recipe.name == name)?;
    (1..=VARIANTS)
        .contains(&rank)
        .then(|| wav::encoded(&recipe.render(rank)))
}

/// `bytes` écrit à `target` sous un nom caché, puis renommé : un nom final
/// ne désigne jamais un fichier à demi écrit.
fn written(target: &Path, bytes: &[u8]) -> Result<(), Error> {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let partial = target.with_file_name(format!(".{name}.partial"));
    fs::write(&partial, bytes).map_err(unwritable(&partial))?;
    fs::rename(&partial, target).map_err(unwritable(target))
}

fn unwritable(path: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |source| Error::Unwritable {
        path: path.to_path_buf(),
        source,
    }
}
