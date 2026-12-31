//! Une suite d'images sur le disque (SV-433) : la trouver, la compter, en
//! refuser les trous.
//!
//! Le chemin d'une suite est son motif, `…/frames/%05d.png` : c'est ce que
//! l'index garde et ce que ffmpeg ouvre (`input.rs`). On le donne tel
//! quel, ou on donne le dossier : celui-ci doit alors porter une seule
//! famille d'images numérotées — `00001.png…` —, et c'est d'elle que le
//! motif se déduit. Deux familles (`color_0001.png` et `depth_0001.exr`)
//! sont un choix que l'appelant fait en donnant le motif.
//!
//! Compter lit le dossier une fois, sans ouvrir une image : les numéros et
//! les tailles suffisent à juger qu'il ne manque rien. C'est ce compte que
//! l'empreinte reprend (`sequence/print.rs`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::domain::{Error, Pattern};

pub(crate) use self::print::fingerprint;

mod print;

/// Les extensions qu'un dossier de rendu porte pour ses images ; le reste
/// du dossier (`.blend1`, notes, vignettes de l'explorateur) est ignoré.
const IMAGE_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "exr", "tif", "tiff", "webp", "bmp", "tga",
];

/// Une suite comptée : son dossier, son motif, et chaque image dans
/// l'ordre de ses numéros, avec sa taille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) dir: PathBuf,
    pub(crate) pattern: Pattern,
    pub(crate) first: u32,
    pub(crate) sizes: Vec<u64>,
}

impl Listing {
    /// Le fichier de l'image de rang `rank` (`0` pour la première).
    pub(crate) fn image(&self, rank: u32) -> PathBuf {
        self.dir
            .join(self.pattern.name(self.first.saturating_add(rank)))
    }
}

/// `path` désigne-t-il une suite d'images — un motif `%05d.png`, ou un
/// dossier — plutôt qu'un fichier ?
#[must_use]
pub fn is_sequence(path: &Path) -> bool {
    pattern_of(path).is_some() || path.is_dir()
}

/// Le motif de `path` s'il en porte un dans son nom.
fn pattern_of(path: &Path) -> Option<Pattern> {
    Pattern::parse(path.file_name()?.to_str()?)
}

/// Le chemin-motif de la suite que `path` désigne : lui-même s'il en est
/// un, celui de l'unique famille d'images d'un dossier sinon.
///
/// # Errors
///
/// [`Error::NotFound`] si le dossier n'existe pas ; [`Error::Unreadable`]
/// s'il ne se lit pas ; [`Error::Unsupported`] s'il ne porte aucune image
/// numérotée, ou plusieurs familles.
pub(crate) fn resolve(path: &Path) -> Result<PathBuf, Error> {
    if pattern_of(path).is_some() {
        return Ok(path.to_path_buf());
    }
    let mut families: Vec<(Pattern, u32)> = Vec::new();
    for name in names(path)? {
        let Some((pattern, number)) = Pattern::of_image(&name).filter(|_| is_image(&name)) else {
            continue;
        };
        // La largeur se juge à l'image de plus petit numéro, la plus
        // courte : `00001.png` dit `%05d`, `1.png` dit `%d`.
        match families
            .iter_mut()
            .find(|(known, _)| known.same_family(&pattern))
        {
            Some(family) if number < family.1 => *family = (pattern, number),
            Some(_) => {}
            None => families.push((pattern, number)),
        }
    }
    match families.as_slice() {
        [(pattern, _)] => Ok(path.join(pattern.file_name())),
        [] => Err(unsupported(
            path,
            "aucune image numérotée dans le dossier".to_owned(),
        )),
        several => {
            let mut found: Vec<String> = several.iter().map(|(p, _)| p.file_name()).collect();
            found.sort();
            let reason = format!(
                "plusieurs suites dans le dossier ({}) : donner le motif",
                found.join(", ")
            );
            Err(unsupported(path, reason))
        }
    }
}

fn is_image(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Compte la suite de motif `pattern` : ses images, de la première à la
/// dernière, sans trou.
///
/// # Errors
///
/// [`Error::NotFound`] si aucune image ne porte le motif ;
/// [`Error::SequenceGap`] avec le numéro de la première qui manque ;
/// [`Error::Unreadable`] si le dossier ou une image ne se lit pas.
pub(crate) fn scan(pattern_path: &Path) -> Result<Listing, Error> {
    let pattern = pattern_of(pattern_path).ok_or_else(|| {
        unsupported(
            pattern_path,
            "le nom ne porte pas de motif %d ou %0Nd".to_owned(),
        )
    })?;
    let dir = pattern_path
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    let mut images: Vec<(u32, PathBuf)> = names(&dir)?
        .into_iter()
        .filter_map(|name| Some((pattern.number(&name)?, dir.join(name))))
        .collect();
    images.sort_unstable();
    let Some(&(first, _)) = images.first() else {
        return Err(Error::NotFound {
            path: pattern_path.to_path_buf(),
        });
    };
    let mut sizes = Vec::with_capacity(images.len());
    for (expected, (number, image)) in (first..).zip(&images) {
        if *number != expected {
            return Err(Error::SequenceGap {
                path: pattern_path.to_path_buf(),
                missing: expected,
            });
        }
        let size = fs::metadata(image)
            .map_err(|source| unreadable(image, source))?
            .len();
        sizes.push(size);
    }
    Ok(Listing {
        dir,
        pattern,
        first,
        sizes,
    })
}

/// Les noms UTF-8 du dossier `dir` ; un nom qui ne l'est pas ne saurait
/// être celui d'une image d'un motif, qui l'est.
fn names(dir: &Path) -> Result<Vec<String>, Error> {
    let read = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let entries = fs::read_dir(read).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => Error::NotFound {
            path: dir.to_path_buf(),
        },
        _ => unreadable(dir, source),
    })?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| unreadable(dir, source))?;
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    Ok(names)
}

fn unsupported(path: &Path, reason: String) -> Error {
    Error::Unsupported {
        path: path.to_path_buf(),
        reason,
    }
}

fn unreadable(path: &Path, source: io::Error) -> Error {
    Error::Unreadable {
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Un dossier neuf portant des fichiers vides de ces noms.
    fn folder(test: &str, names: &[&str]) -> Result<PathBuf, io::Error> {
        let dir =
            std::env::temp_dir().join(format!("svarog-sequence-{}-{test}", std::process::id()));
        fs::create_dir_all(&dir)?;
        for name in names {
            fs::write(dir.join(name), b"")?;
        }
        Ok(dir)
    }

    #[test]
    fn a_folder_gives_the_pattern_of_its_only_family_and_ignores_other_files() -> TestResult {
        let dir = folder(
            "one",
            &["00002.png", "00001.png", "scene.blend1", "notes.txt"],
        )?;
        assert_eq!(resolve(&dir)?, dir.join("%05d.png"));
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_folder_with_two_families_is_refused_naming_both() -> TestResult {
        let dir = folder("two", &["color_0001.png", "depth_0001.exr"])?;
        let refusal =
            resolve(&dir).map_or_else(|error| error.to_string(), |p| p.display().to_string());
        assert!(
            refusal.contains("color_%04d.png, depth_%04d.exr"),
            "{refusal}"
        );
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_scan_counts_from_the_first_number_and_names_the_first_hole() -> TestResult {
        let dir = folder("scan", &["f_0100.png", "f_0101.png", "f_0103.png"])?;
        match scan(&dir.join("f_%04d.png")) {
            Err(Error::SequenceGap { missing, .. }) => assert_eq!(missing, 102),
            other => return Err(format!("attendu SequenceGap, obtenu {other:?}").into()),
        }
        fs::remove_file(dir.join("f_0103.png"))?;
        let listing = scan(&dir.join("f_%04d.png"))?;
        assert_eq!((listing.first, listing.sizes.len()), (100, 2));
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
