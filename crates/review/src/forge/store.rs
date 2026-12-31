//! Ce que l'onglet Générer écrit sur le disque (SV-472) : le fichier d'un
//! résultat à côté du fil, le fil lui-même, et la copie d'un résultat dans
//! la bibliothèque, rangée par sorte.
//!
//! **Le format des bruitages est celui de `docs/mcp/bruitages.md`** : un
//! bruitage va dans `Bruitages/<nom>/`, sous un nom qui ne commence pas
//! par `<nom>-<chiffres>` (`<nom>-<compte>-<tour>`), écrit sous
//! `.<fichier>.partial` puis renommé, jamais par-dessus un autre ; sa
//! provenance dans un `.<fichier>.json` caché. `add_sfx` le pose alors par
//! son nom.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::thread::{Request, Thread};
use crate::domain::Shelf;
use crate::provider::Capability;

/// Le nom du fil, dans le dossier des générations du projet.
pub(crate) const THREAD: &str = "fil.json";
/// Combien de mots de l'invite font un nom.
const WORDS: usize = 3;

/// Un nom de fichier tiré de `prompt` : minuscules sans accent, chiffres
/// et tirets, ses premiers mots ; `son` s'il n'en reste rien.
pub(crate) fn slug(prompt: &str) -> String {
    let folded: String = prompt
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    let words: Vec<&str> = folded.split_whitespace().take(WORDS).collect();
    if words.is_empty() {
        "son".to_owned()
    } else {
        words.join("-")
    }
}

/// L'extension d'un son de type `mime`, s'il est connu.
pub(crate) fn extension(mime: &str) -> Option<&'static str> {
    let mime = mime.split(';').next().unwrap_or_default().trim();
    match mime {
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some("wav"),
        "audio/ogg" => Some("ogg"),
        "audio/opus" => Some("opus"),
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/mp4" | "audio/aac" => Some("m4a"),
        _ => None,
    }
}

/// Écrit `bytes` dans `dir` sous `<stem>.<ext>`, ou un nom voisin libre ;
/// d'abord sous un nom caché, renommé une fois entier.
pub(crate) fn written(dir: &Path, (stem, ext): (&str, &str), bytes: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let mut path = dir.join(format!("{stem}.{ext}"));
    let mut rank = 2_u32;
    while path.exists() {
        path = dir.join(format!("{stem}-v{rank}.{ext}"));
        rank += 1;
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let partial = dir.join(format!(".{}.partial", name.unwrap_or_default()));
    fs::write(&partial, bytes)?;
    fs::rename(&partial, &path)?;
    Ok(path)
}

/// Le fil écrit dans `dir`, d'abord sous un nom caché.
pub(crate) fn keep(dir: &Path, thread: &Thread) -> io::Result<()> {
    let bytes = thread.write().map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    let partial = dir.join(format!(".{THREAD}.partial"));
    fs::write(&partial, bytes)?;
    fs::rename(&partial, dir.join(THREAD))
}

/// La catégorie de la bibliothèque qui range `kind`.
pub(crate) const fn shelf(kind: Capability) -> Shelf {
    match kind {
        Capability::Effect => Shelf::Effects,
        Capability::Music => Shelf::Music,
        _ => Shelf::Voices,
    }
}

/// Copie `file`, le résultat du tour `id` demandé par `request`, dans la
/// bibliothèque `library`, sous le nom `name` ; rend sa place, telle que
/// la carte la dit (`Bruitages/whoosh`).
pub(crate) fn shelve(
    file: &Path,
    library: &Path,
    (id, name): (u32, &str),
    request: &Request,
) -> io::Result<String> {
    let name = slug(name);
    let category = shelf(request.kind).folder();
    let (dir, place) = if request.kind == Capability::Effect {
        (
            library.join(category).join(&name),
            format!("{category}/{name}"),
        )
    } else {
        (library.join(category), category.to_owned())
    };
    let ext = file
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned());
    let account = slug(&request.account.replace(':', " "));
    let stem = format!("{name}-{account}-{id}");
    let bytes = fs::read(file)?;
    let copied = written(&dir, (&stem, &ext.unwrap_or_default()), &bytes)?;
    let note = json!({
        "provider": request.account,
        "prompt": request.prompt,
        "kind": request.kind.name(),
    });
    if let Some(copied) = copied.file_name() {
        let hidden = dir.join(format!(".{}.json", copied.to_string_lossy()));
        // La provenance n'est qu'une note : le son est rangé sans elle.
        let _ = fs::write(hidden, note.to_string());
    }
    Ok(place)
}
