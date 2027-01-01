//! Les extensions trouvées dans le dossier `extensions/` des données de
//! Svarog (ADR 0019) : une par sous-dossier, son manifeste lu et jugé, et
//! son empreinte prise sur les octets mêmes qui ont été jugés.
//!
//! **Un dossier sans manifeste lisible se montre quand même**, avec sa
//! raison : l'auteur qui vient de le déposer doit voir pourquoi rien ne se
//! lance, plutôt qu'une liste où son extension manque.
//!
//! **Le manifeste se lit borné** : un fichier énorme posé là n'a pas à
//! remplir la mémoire de la fenêtre.
//!
//! **Les fichiers du paquet que nomment ses effets** (SV-541) se
//! résolvent ici, sous le dossier trouvé : un fichier absent, ou dont la
//! cible sort du dossier, refuse le manifeste comme une règle enfreinte.

use std::fmt::Write as _;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::manifest::{Manifest, ManifestError};

/// Le nom du manifeste, dans le dossier d'une extension.
pub const MANIFEST: &str = "extension.toml";
/// Le plus gros manifeste lu.
const MANIFEST_MAX: u64 = 64 * 1024;

/// Une extension trouvée, valide ou non.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Le nom de son dossier.
    pub folder: String,
    /// Son dossier, d'où sa commande est lancée.
    pub dir: PathBuf,
    /// L'empreinte SHA-256 du manifeste, en hexadécimal ; vide s'il ne se
    /// lit pas.
    pub digest: String,
    /// Le manifeste validé, ou pourquoi il est refusé.
    pub manifest: Result<Manifest, ManifestError>,
}

/// Les extensions du dossier `root`, par nom de dossier ; aucune s'il
/// n'existe pas ou ne se lit pas.
#[must_use]
pub fn scan(root: &Path) -> Vec<Found> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<Found> = entries
        .filter_map(Result::ok)
        // Un dossier caché n'est pas une extension : c'est là qu'une
        // installation se prépare (SV-511).
        .filter(|entry| {
            entry.path().is_dir() && !entry.file_name().to_string_lossy().starts_with('.')
        })
        .map(|entry| read(&entry.path(), &entry.file_name().to_string_lossy()))
        .collect();
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    found
}

/// L'extension du dossier `dir`, nommé `folder`.
pub(crate) fn read(dir: &Path, folder: &str) -> Found {
    let (digest, manifest) = match bytes(&dir.join(MANIFEST)) {
        Ok(bytes) => (
            digest(&bytes),
            judge(&bytes, folder).and_then(|manifest| manifest.rooted(dir)),
        ),
        Err(reason) => (String::new(), Err(ManifestError::Syntax(reason))),
    };
    Found {
        folder: folder.to_owned(),
        dir: dir.to_path_buf(),
        digest,
        manifest,
    }
}

/// Les octets du manifeste, bornés ; ou pourquoi ils ne se lisent pas.
pub(crate) fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|_| format!("{MANIFEST} absent ou illisible"))?;
    let mut bytes = Vec::new();
    file.take(MANIFEST_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MANIFEST_MAX {
        return Err(format!("{MANIFEST} de plus de 64 Kio"));
    }
    Ok(bytes)
}

/// Le manifeste que `bytes` porte, s'il est de l'UTF-8 valide et jugé bon.
fn judge(bytes: &[u8], folder: &str) -> Result<Manifest, ManifestError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ManifestError::Syntax("le fichier n'est pas de l'UTF-8".into()))?;
    Manifest::parse(text, folder)
}

/// L'empreinte SHA-256 de `bytes`, en hexadécimal minuscule.
pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            // Écrire dans une `String` n'échoue pas.
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}
