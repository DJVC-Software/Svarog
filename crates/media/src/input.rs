//! Ce que ffmpeg reçoit pour ouvrir un média : `-i <chemin>`, précédé,
//! pour une suite d'images (SV-433), de sa cadence et de son premier
//! numéro.
//!
//! Sans `-framerate`, `image2` lit toute suite à 25 i/s ; sans
//! `-start_number`, il ne cherche la première image que parmi les numéros
//! 0 à 4. Les deux viennent de la description gardée à l'import
//! ([`ImageSequence`]), à chaque ouverture et chez chaque adaptateur : la
//! vignette, le proxy, la trame et les coupes lisent les trames que
//! l'import a comptées.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::domain::{Error, ImageSequence, MediaInfo, Pattern};
use crate::launch;

/// Les arguments qui ouvrent `path`, décrit par `info`, jusqu'au chemin
/// compris.
pub(crate) fn arguments(path: &Path, info: &MediaInfo) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(6);
    if let Some(sequence) = info.sequence {
        args.extend(sequence_options(sequence));
    }
    args.push("-i".into());
    args.push(path.into());
    args
}

/// `-framerate <num/den> -start_number <n>` : ce qui précède `-i` pour
/// une suite.
pub(crate) fn sequence_options(sequence: ImageSequence) -> [OsString; 4] {
    let rate = format!("{}/{}", sequence.rate.num(), sequence.rate.den());
    [
        "-framerate".into(),
        rate.into(),
        "-start_number".into(),
        sequence.first.to_string().into(),
    ]
}

/// `path` est-il là ? Pour une suite, c'est sa première image qui en
/// répond : le motif, lui, n'est le nom d'aucun fichier.
///
/// # Errors
///
/// Celles de [`launch::check_exists`], sur le fichier jugé.
pub(crate) fn check_exists(path: &Path, info: &MediaInfo) -> Result<(), Error> {
    match info
        .sequence
        .and_then(|sequence| first_image(path, sequence))
    {
        Some(image) => launch::check_exists(&image).map_err(|_| Error::NotFound {
            path: path.to_path_buf(),
        }),
        None => launch::check_exists(path),
    }
}

/// La première image de la suite de motif `path`.
pub(crate) fn first_image(path: &Path, sequence: ImageSequence) -> Option<PathBuf> {
    let pattern = Pattern::parse(path.file_name()?.to_str()?)?;
    Some(path.with_file_name(pattern.name(sequence.first)))
}
