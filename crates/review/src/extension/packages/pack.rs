//! Les archives et l'index du catalogue, fabriqués depuis
//! `examples/extensions/` : ce que `just paquets` écrit pour la
//! publication, et rien de plus. Rien ne part sur le réseau.
//!
//! **Une archive se refait à l'octet près** : fichiers triés par chemin,
//! date nulle, propriétaire zéro, droits 644 partout, gzip au même niveau.
//! Le dépôt garde ainsi son `packages/index.json`, et une épreuve vérifie
//! qu'il est bien celui que les exemples donnent. Les droits sont les
//! mêmes sur tous les systèmes, parce que Windows n'a pas de bit
//! d'exécution à relire ; un paquet qui porterait un binaire le dira.
//!
//! **Le rayon et la version minimale de Svarog** d'un paquet viennent de
//! `packages/sources.toml`, pas du manifeste : c'est le catalogue qui les
//! décide, pas l'auteur. Un exemple sans entrée y est refusé.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Deserialize;

use super::index::{Category, FORMAT, Index, Package};
use crate::extension::catalog::{MANIFEST, digest, read};
use crate::extension::manifest::Manifest;

/// Où les archives se téléchargent une fois jointes à leur version.
const RELEASES: &str = "https://github.com/DJVC-Software/Svarog/releases/download";

/// Ce que `packages/sources.toml` dit d'un paquet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    category: Category,
    svarog: String,
}

/// Ce qui empêche de fabriquer le catalogue.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// Un fichier ne se lit ou ne s'écrit pas.
    #[error("{} : {source}", path.display())]
    Io {
        /// Le chemin en cause.
        path: PathBuf,
        /// L'erreur du système.
        source: io::Error,
    },
    /// Un exemple dont le manifeste est refusé.
    #[error("{name} : {reason}")]
    Manifest {
        /// L'exemple.
        name: String,
        /// Le refus.
        reason: String,
    },
    /// `sources.toml` ne se lit pas, ou ne nomme pas un exemple.
    #[error("sources du catalogue : {0}")]
    Sources(String),
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> PackError + '_ {
    move |source| PackError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Ce que [`pack`] a écrit.
#[derive(Debug)]
pub struct Packed {
    /// L'index, tel qu'écrit dans `index.json`.
    pub index: Index,
    /// Les archives, une par paquet, dans l'ordre de l'index.
    pub archives: Vec<PathBuf>,
}

/// Une archive par dossier de `examples`, et leur `index.json`, écrits
/// dans `out` ; `sources` est le fichier `packages/sources.toml`.
///
/// # Errors
///
/// [`PackError`] dit quel fichier ou quel exemple a manqué.
pub fn pack(examples: &Path, sources: &Path, out: &Path) -> Result<Packed, PackError> {
    let text = fs::read_to_string(sources).map_err(io_at(sources))?;
    let entries: BTreeMap<String, Entry> =
        toml::from_str(&text).map_err(|error| PackError::Sources(error.message().to_owned()))?;
    fs::create_dir_all(out).map_err(io_at(out))?;
    let mut packed = Packed {
        index: Index {
            format: FORMAT,
            packages: Vec::new(),
        },
        archives: Vec::new(),
    };
    for dir in folders(examples)? {
        let (package, archive) = one(&dir, &entries, out)?;
        packed.index.packages.push(package);
        packed.archives.push(archive);
    }
    let mut json = serde_json::to_string_pretty(&packed.index)
        .map_err(|error| PackError::Sources(error.to_string()))?;
    json.push('\n');
    let index = out.join("index.json");
    fs::write(&index, json).map_err(io_at(&index))?;
    Ok(packed)
}

/// Les dossiers de `examples`, par nom.
fn folders(examples: &Path) -> Result<Vec<PathBuf>, PackError> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(examples)
        .map_err(io_at(examples))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join(MANIFEST).is_file())
        .collect();
    dirs.sort();
    Ok(dirs)
}

/// Le paquet de l'exemple `dir`, et son archive écrite dans `out`.
fn one(
    dir: &Path,
    entries: &BTreeMap<String, Entry>,
    out: &Path,
) -> Result<(Package, PathBuf), PackError> {
    let folder = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let manifest = read(dir, &folder)
        .manifest
        .map_err(|error| PackError::Manifest {
            name: folder.clone(),
            reason: error.to_string(),
        })?;
    let entry = entries
        .get(&manifest.name)
        .ok_or_else(|| PackError::Sources(format!("aucune entrée pour « {} »", manifest.name)))?;
    let file = format!("{}-{}.tar.gz", manifest.name, manifest.version);
    let bytes = archive(dir, &manifest.name)?;
    let path = out.join(&file);
    fs::write(&path, &bytes).map_err(io_at(&path))?;
    let package = Package {
        url: format!(
            "{RELEASES}/paquet-{}-{}/{file}",
            manifest.name, manifest.version
        ),
        size: bytes.len() as u64,
        sha256: digest(&bytes),
        category: entry.category,
        svarog: entry.svarog.clone(),
        provides: provides(&manifest),
        name: manifest.name,
        title: manifest.title,
        description: manifest.description,
        version: manifest.version,
    };
    Ok((package, path))
}

/// Les mots de `provides` que le manifeste a jugés.
fn provides(manifest: &Manifest) -> Vec<String> {
    let said = [
        (manifest.tools, "tools"),
        (manifest.connector.is_some(), "connector"),
        (manifest.pane.is_some(), "panel"),
        (!manifest.generators.is_empty(), "generator"),
        (!manifest.effects.is_empty(), "effect"),
        (!manifest.transitions.is_empty(), "transition"),
    ];
    said.iter()
        .filter(|(yes, _)| *yes)
        .map(|(_, word)| (*word).to_owned())
        .collect()
}

/// Les fichiers de `dir`, triés, sous `name/` dans une archive `.tar.gz`
/// qui se refait à l'octet près.
fn archive(dir: &Path, name: &str) -> Result<Vec<u8>, PackError> {
    let mut files = Vec::new();
    walk(dir, Path::new(name), &mut files)?;
    files.sort();
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::new(9)));
    for (inside, path) in &files {
        let bytes = fs::read(path).map_err(io_at(path))?;
        let mut header = tar::Header::new_ustar();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.set_uid(0);
        header.set_gid(0);
        header.set_entry_type(tar::EntryType::Regular);
        builder
            .append_data(&mut header, inside, bytes.as_slice())
            .map_err(io_at(path))?;
    }
    let gz = builder.into_inner().map_err(io_at(dir))?;
    gz.finish().map_err(io_at(dir))
}

/// Les fichiers sous `dir`, chacun avec son chemin dans l'archive ; ni les
/// noms cachés, ni les caches de Python, qu'un essai local laisse.
fn walk(dir: &Path, inside: &Path, files: &mut Vec<(String, PathBuf)>) -> Result<(), PackError> {
    for entry in fs::read_dir(dir).map_err(io_at(dir))? {
        let entry = entry.map_err(io_at(dir))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "__pycache__" {
            continue;
        }
        let path = entry.path();
        let kind = entry.file_type().map_err(io_at(&path))?;
        let below = inside.join(&name);
        if kind.is_dir() {
            walk(&path, &below, files)?;
        } else if kind.is_file() {
            // Des `/` dans l'archive, sous Windows aussi.
            let key = below.to_string_lossy().replace('\\', "/");
            files.push((key, path));
        }
    }
    Ok(())
}
