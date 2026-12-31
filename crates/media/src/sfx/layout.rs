//! La lecture du dossier de bruitages : quels noms, quelles variantes,
//! dans quel ordre (le format est dit dans `sfx.rs`).
//!
//! **Le disque fait foi.** Rien n'est indexé à part : un son déposé paraît
//! à la lecture suivante, un son retiré disparaît. Les fichiers cachés
//! (un point en tête, dont les écritures en cours) et ceux qui ne sont pas
//! du son sont tus.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::Sound;
use crate::domain::Error;

/// Les extensions qu'une variante peut porter, en minuscules.
pub(super) const AUDIO: [&str; 8] = ["wav", "flac", "mp3", "ogg", "opus", "m4a", "aif", "aiff"];

/// Les noms de `dir`, chacun avec ses variantes ordonnées.
pub(super) fn sounds(dir: &Path) -> Result<Vec<Sound>, Error> {
    let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in visible(dir)? {
        if path.is_dir() {
            let name = file_name(&path);
            let files = visible(&path)?.into_iter().filter(|file| is_audio(file));
            found.entry(name).or_default().extend(files);
        } else if is_audio(&path) {
            found.entry(loose_name(&path)).or_default().push(path);
        }
    }
    Ok(found
        .into_iter()
        .filter(|(_, variants)| !variants.is_empty())
        .map(|(name, mut variants)| {
            variants.sort_by_key(|path| order(&name, path));
            Sound { name, variants }
        })
        .collect())
}

/// Ce que `dir` contient, sans les entrées cachées ; rien s'il n'existe pas.
pub(super) fn visible(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let unreadable = |source: io::Error| Error::Unreadable {
        path: dir.to_path_buf(),
        source,
    };
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(absent) if absent.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(other) => return Err(unreadable(other)),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry.map_err(unreadable)?.path();
        if !file_name(&path).starts_with('.') {
            paths.push(path);
        }
    }
    Ok(paths)
}

/// La clé de tri d'une variante de `name` : les générées (`name-3.wav`)
/// d'abord, par leur numéro, puis les autres par nom, sans égard à la casse.
fn order(name: &str, path: &Path) -> (u8, u32, String) {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let rank = stem
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|digits| digits.parse::<u32>().ok());
    match rank {
        Some(rank) => (0, rank, String::new()),
        None => (1, 0, file_name(path).to_lowercase()),
    }
}

/// Le nom d'un fichier posé à la racine : son nom sans extension, privé
/// d'un dernier `-<chiffres>`, qui en fait une variante.
fn loose_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    match stem.rsplit_once('-') {
        Some((base, rank))
            if !base.is_empty() && !rank.is_empty() && rank.bytes().all(|b| b.is_ascii_digit()) =>
        {
            base.to_owned()
        }
        _ => stem,
    }
}

fn is_audio(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|ext| AUDIO.contains(&ext.to_string_lossy().to_lowercase().as_str()))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
