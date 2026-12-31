//! La police de l'interface, prise sur le poste.
//!
//! egui est pris sans `default_fonts` (Cargo.toml du workspace) : ses
//! polices embarquées ne sont pas sous une licence de deny.toml. Il n'a
//! donc aucune police tant qu'on ne lui en donne pas une, et un texte
//! posé sans police ne s'affiche pas, sans erreur. La police vient du
//! poste, par l'index que `render` tient pour les calques texte.
//!
//! Piège : epaint ne rend pas d'erreur sur des octets qui ne sont pas une
//! police, il panique au début de la passe qui les charge (`fonts.rs:990`
//! d'epaint 0.36.2). `FontFace::new` n'y échoue que sur
//! `skrifa::FontRef::from_index` : la même lecture est faite ici, avant
//! egui, si bien qu'une [`SystemFont`] construite est une police
//! qu'epaint charge.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use skrifa::FontRef;
use skrifa::raw::ReadError;
use svarog_render::FontIndex;

/// Les familles essayées, dans cet ordre : celle de l'interface de
/// Windows, celles de GNOME et de KDE, puis les deux que les distributions
/// installent presque toujours ; enfin celle que macOS installe toujours
/// (`/System/Library/Fonts/Helvetica.ttc`), qu'aucun Linux ne porte avant
/// les quatre autres (SV-383).
///
/// Le cyrillique serbe n'est vérifié que pour Segoe UI : ses trente
/// lettres, capitales et minuscules, sont dans la table `cmap` de
/// `C:\Windows\Fonts\segoeui.ttf` (fontTools 4.62.1, Windows 11, le
/// 2026-09-29). Les cinq autres ne sont pas vérifiées ici.
const FAMILIES: [&str; 6] = [
    "Segoe UI",
    "Cantarell",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Helvetica",
];

/// Une police du poste qu'epaint chargera sans paniquer.
pub struct SystemFont {
    pub(crate) family: &'static str,
    pub(crate) bytes: Vec<u8>,
    /// L'index d'où elle vient, que les titres de la lecture reprennent
    /// (SV-470) : le poste n'est lu qu'une fois.
    pub(crate) index: Arc<FontIndex>,
}

// À la main : dérivé, `Debug` écrirait le fichier entier, octet par octet.
impl fmt::Debug for SystemFont {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SystemFont")
            .field("family", &self.family)
            .field("bytes", &self.bytes.len())
            .field("index", &self.index)
            .finish()
    }
}

/// Pourquoi le poste n'a pas donné de police.
#[derive(Debug, thiserror::Error)]
pub enum FontError {
    /// Aucune des familles essayées n'est connue du poste.
    #[error("police introuvable")]
    NotFound,
    /// Le fichier que l'index nomme ne se lit pas.
    #[error("lire la police {} : {source}", path.display())]
    Read {
        /// Fichier nommé par l'index.
        path: PathBuf,
        /// Détail du système.
        source: io::Error,
    },
    /// Le fichier se lit, mais ce n'est pas une police.
    #[error("police illisible {} : {source}", path.display())]
    Unreadable {
        /// Fichier nommé par l'index.
        path: PathBuf,
        /// Ce que skrifa refuse.
        source: ReadError,
    },
}

impl SystemFont {
    /// La police de l'interface, la première de la liste que le poste
    /// connaît.
    ///
    /// Bloquant : une lecture du registre sous Windows, un processus
    /// `fc-list` ailleurs, puis le fichier.
    ///
    /// # Errors
    ///
    /// [`FontError::NotFound`] si le poste ne connaît aucune des familles
    /// (un macOS sans fontconfig, un conteneur sans polices) ; les deux
    /// autres variantes si le fichier retenu ne se lit pas ou n'est pas
    /// une police.
    pub fn detect() -> Result<Self, FontError> {
        find(&Arc::new(FontIndex::detect()))
    }

    /// Les polices du poste, d'où celle-ci vient : celles des titres que
    /// la fenêtre dessine pendant la lecture (SV-470).
    #[must_use]
    pub fn fonts(&self) -> Arc<FontIndex> {
        Arc::clone(&self.index)
    }
}

/// La première famille de [`FAMILIES`] que `index` résout, lue et
/// vérifiée. Une famille dont le fichier est illisible arrête la
/// recherche plutôt que de passer à la suivante : la police changerait
/// d'un poste à l'autre sans que rien ne le dise.
fn find(index: &Arc<FontIndex>) -> Result<SystemFont, FontError> {
    let (family, path) = FAMILIES
        .into_iter()
        .find_map(|family| Some((family, index.resolve(family)?)))
        .ok_or(FontError::NotFound)?;
    let bytes = fs::read(path).map_err(|source| FontError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    check(path, &bytes)?;
    Ok(SystemFont {
        family,
        bytes,
        index: Arc::clone(index),
    })
}

/// La lecture sur laquelle `FontFace::new` d'epaint échouerait. Index 0 :
/// l'index du poste nomme un fichier, jamais une face d'une collection
/// `.ttc`, et epaint ouvre la première.
fn check(path: &Path, bytes: &[u8]) -> Result<(), FontError> {
    FontRef::from_index(bytes, 0)
        .map(drop)
        .map_err(|source| FontError::Unreadable {
            path: path.to_path_buf(),
            source,
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Le plus petit fichier que skrifa ouvre : l'en-tête d'une police
    /// TrueType (version `0x00010000`) sans aucune table. Construit ici
    /// plutôt que lu sur le poste : aucune police n'est dans le dépôt, et
    /// l'épreuve ne dépend pas de celles du poste. `mark` rend deux
    /// fichiers distincts, skrifa ne lisant pas au-delà de l'en-tête.
    pub(crate) fn bare_font(mark: u8) -> Vec<u8> {
        let mut bytes = vec![0, 1, 0, 0];
        bytes.extend([0; 8]);
        bytes.push(mark);
        bytes
    }

    // Un dossier par test, dans le dossier temporaire du système : deux
    // tests ne se marchent pas dessus.
    fn temp_dir(name: &str) -> io::Result<PathBuf> {
        let dir =
            std::env::temp_dir().join(format!("svarog-review-font-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn bytes_that_are_not_a_font_are_refused_before_egui() -> TestResult {
        let dir = temp_dir("refus")?;
        let path = dir.join("faux.ttf");
        fs::write(&path, "pas une police")?;
        let index: FontIndex = [("DejaVu Sans", &path)].into_iter().collect();
        let error = find(&Arc::new(index.clone()))
            .err()
            .ok_or("un texte n'est pas une police")?;
        assert!(
            matches!(&error, FontError::Unreadable { path: refused, .. } if *refused == path),
            "{error:?}"
        );
        Ok(())
    }

    #[test]
    fn the_first_family_of_the_list_the_system_knows_is_the_one_loaded() -> TestResult {
        let dir = temp_dir("ordre")?;
        let (dejavu, segoe) = (dir.join("dejavu.ttf"), dir.join("segoe.ttf"));
        fs::write(&dejavu, bare_font(1))?;
        fs::write(&segoe, bare_font(2))?;
        // L'ordre de l'index n'est pas celui de la liste : c'est la liste
        // qui décide.
        let index: FontIndex = [("DejaVu Sans", &dejavu), ("Segoe UI", &segoe)]
            .into_iter()
            .collect();
        let font = find(&Arc::new(index.clone()))?;
        assert_eq!(font.family, "Segoe UI");
        assert_eq!(font.bytes, bare_font(2));
        Ok(())
    }

    #[test]
    fn a_system_without_any_listed_family_has_no_font() -> TestResult {
        let dir = temp_dir("aucune")?;
        let path = dir.join("comic.ttf");
        fs::write(&path, bare_font(3))?;
        let index: FontIndex = [("Comic Sans MS", &path)].into_iter().collect();
        assert!(matches!(
            find(&Arc::new(index.clone())),
            Err(FontError::NotFound)
        ));
        assert_eq!(FontError::NotFound.to_string(), "police introuvable");
        Ok(())
    }

    #[test]
    fn a_listed_file_that_is_gone_is_a_read_error_naming_it() {
        let path = std::env::temp_dir().join("svarog-review-font-absente.ttf");
        let index: FontIndex = [("Noto Sans", &path)].into_iter().collect();
        let error = find(&Arc::new(index.clone())).err();
        assert!(
            matches!(&error, Some(FontError::Read { path: missing, .. }) if *missing == path),
            "{error:?}"
        );
    }
}
