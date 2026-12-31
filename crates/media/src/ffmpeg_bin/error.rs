//! Erreurs de la détection des binaires ffmpeg (docs/INGENIERIE.md § 2.4).
//!
//! Distinctes de [`crate::Error`], l'erreur du domaine (un média qui ne se
//! sonde pas) : ici il s'agit de l'outil, pas du média, et `TooOld` porte
//! une [`Version`] qui n'a rien à faire dans le domaine. Exportée sous le nom
//! `BinariesError`.

use std::path::PathBuf;

use svarog_platform::process;

use super::Version;

/// Ce qui empêche de sonder, d'extraire ou de vérifier un média.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Aucun répertoire parcouru ne porte à la fois `ffmpeg` et `ffprobe` :
    /// on ne mélange pas deux installations.
    #[error("ffmpeg et ffprobe introuvables ; parcouru : {}", list(searched))]
    NotFound {
        /// Répertoires examinés, dans l'ordre : `SVAROG_FFMPEG_DIR` puis le `PATH`.
        searched: Vec<PathBuf>,
    },
    /// Le ffmpeg trouvé est antérieur à la version minimale : `xfade`,
    /// `loudnorm` ou `-progress` y sont absents ou différents.
    #[error("ffmpeg {found} trouvé, {required} au moins requis")]
    TooOld {
        /// Version lue dans `ffmpeg -version`.
        found: Version,
        /// Version minimale exigée.
        required: Version,
    },
    /// Un filtre que le rendu emploie manque à cette construction de ffmpeg
    /// (option de compilation absente, bibliothèque non liée).
    #[error("filtre ffmpeg « {name} » absent de cette construction")]
    MissingFilter {
        /// Nom du filtre, tel que `ffmpeg -filters` l'écrirait.
        name: String,
    },
    /// `ffmpeg -version` n'a pas rendu de version `majeure.mineure` : ce
    /// n'est pas un ffmpeg, ou c'est un instantané git sans numéro.
    #[error("version ffmpeg illisible : « {output} »")]
    Unparseable {
        /// Ligne où la version était attendue, telle que reçue.
        output: String,
    },
    /// Le binaire trouvé ne s'est pas laissé interroger.
    #[error("interroger ffmpeg : {source}")]
    Launch {
        /// Échec de lancement, de suivi ou dépassement du délai.
        source: process::Error,
    },
}

fn list(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
