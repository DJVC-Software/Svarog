//! Le répertoire frère `<nom>.svarog.d/` (ADR 0005) : où vit ce qui est
//! lourd ou coûteux à refaire, et dont le fichier ne porte que la
//! référence.
//!
//! **Ces chemins-là se dérivent, ils ne se lisent pas.** Un chemin de
//! média est écrit dans le fichier, donc jugé contre les racines de
//! l'appelant avant toute sonde (`load.rs`) ; un `.srt` de sous-titres
//! est nommé par la langue sous laquelle le projet le range
//! (`subtitles.rs`), et son chemin est une fonction pure de celui du
//! projet. Un `.svarog` forgé ne peut donc pas faire lire un fichier
//! quelconque au rendu, et il n'y a rien de plus à borner ici.

use std::path::{Path, PathBuf};

use svarog_speech::LanguageTag;

/// Ce qui s'ajoute au nom du fichier de projet pour nommer son répertoire
/// frère : `projet.svarog` a `projet.svarog.d/` (ADR 0005).
const SIBLING_EXTENSION: &str = "d";

/// Le répertoire du répertoire frère où vivent les `.srt` :
/// `<projet>.svarog.d/subtitles/`.
const SUBTITLES_DIR: &str = "subtitles";

/// Le répertoire du répertoire frère où vivent les rendus de lecture de
/// la fenêtre (SV-366) : `<projet>.svarog.d/playback/`.
const PLAYBACK_DIR: &str = "playback";

/// Le répertoire du répertoire frère où vivent les fichiers des médias
/// générés (SV-512) : `<projet>.svarog.d/generated/`.
const GENERATED_DIR: &str = "generated";

/// Le répertoire du répertoire frère où vivent les analyses de
/// stabilisation (SV-522) : `<projet>.svarog.d/stabilize/`.
const STABILIZE_DIR: &str = "stabilize";

/// Le dossier, sous le répertoire frère, des rendus des blocs imbriqués
/// (SV-525).
const NESTED_DIR: &str = "nested";

/// Ce qui suit le nom d'une langue : `sr-Latn.srt`.
const SRT_EXTENSION: &str = "srt";

/// Le fichier `.srt` de `language` pour le projet écrit en `project` :
/// `<projet>.svarog.d/subtitles/<langue>.srt`.
///
/// **Dérivé, jamais lu dans le fichier de projet** (`subtitles.rs`). Une
/// étiquette de langue est validée par son domaine — deux ou trois
/// lettres, une écriture de quatre, une région de deux lettres ou trois
/// chiffres, séparées par `-` — et ne peut donc porter ni séparateur de
/// chemin, ni `..`, ni lettre de lecteur : le nom construit ici reste un
/// nom de fichier sous ce répertoire.
pub(crate) fn subtitle_file(project: &Path, language: &LanguageTag) -> PathBuf {
    subtitles_dir(project).join(format!("{language}.{SRT_EXTENSION}"))
}

/// Le répertoire des `.srt` du projet écrit en `project`.
pub(crate) fn subtitles_dir(project: &Path) -> PathBuf {
    // `with_added_extension` plutôt que `with_extension` : `projet.svarog`
    // garde son `.svarog`, comme le `.lock`, le `.tmp` et le `.bak` que
    // `save.rs` nomme de la même façon.
    project
        .with_added_extension(SIBLING_EXTENSION)
        .join(SUBTITLES_DIR)
}

/// Le répertoire des rendus de lecture du projet écrit en `project`.
pub(crate) fn playback_dir(project: &Path) -> PathBuf {
    project
        .with_added_extension(SIBLING_EXTENSION)
        .join(PLAYBACK_DIR)
}

/// Le cache des médias générés du projet écrit en `project`.
pub(crate) fn generated_dir(project: &Path) -> PathBuf {
    project
        .with_added_extension(SIBLING_EXTENSION)
        .join(GENERATED_DIR)
}

/// Le cache des analyses de stabilisation du projet écrit en `project`.
pub(crate) fn stabilize_dir(project: &Path) -> PathBuf {
    project
        .with_added_extension(SIBLING_EXTENSION)
        .join(STABILIZE_DIR)
}

/// Le cache des rendus des blocs imbriqués du projet écrit en `project`.
pub(crate) fn nested_dir(project: &Path) -> PathBuf {
    project
        .with_added_extension(SIBLING_EXTENSION)
        .join(NESTED_DIR)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    /// Un chemin absolu de cet OS, composant par composant.
    fn absolute(parts: &[&str]) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        parts
            .iter()
            .fold(PathBuf::from(root), |path, part| path.join(part))
    }

    /// Le `.srt` d'une langue est sous le répertoire frère du projet, et
    /// son nom est l'étiquette dans sa graphie conventionnelle : c'est la
    /// clé de la carte, jamais ce que l'agent a tapé.
    #[test]
    fn a_subtitle_file_hangs_under_the_sibling_directory_of_the_project()
    -> Result<(), Box<dyn StdError>> {
        let project = absolute(&["p", "projet.svarog"]);
        let tag = LanguageTag::parse("SR-latn-rs")?;
        assert_eq!(
            subtitle_file(&project, &tag),
            absolute(&["p", "projet.svarog.d", "subtitles", "sr-Latn-RS.srt"]),
            "le nom du projet garde son extension, comme pour le .lock"
        );
        assert_eq!(
            subtitle_file(&project, &tag)
                .parent()
                .ok_or("sans parent")?,
            subtitles_dir(&project)
        );
        Ok(())
    }
}
