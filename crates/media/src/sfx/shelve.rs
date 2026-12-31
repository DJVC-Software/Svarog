//! Ranger de vrais bruitages (SV-489) : chaque son d'un dossier choisi
//! devient une variante d'un nom de la bibliothèque, mis au propre comme
//! un son généré (`clean.rs`).
//!
//! **Le dossier source n'est jamais touché.** ffmpeg le lit, et rien
//! n'est écrit ailleurs que dans `Bruitages/<nom>/`.
//!
//! **Le nom d'une variante rangée** : `<nom>-<rang>-<source>.wav`, le rang
//! sur trois chiffres, à la suite du plus grand déjà rangé sous ce nom,
//! puis le nom du fichier source, en minuscules et tirets. Jamais
//! `<nom>-<chiffres>.wav`, que la génération se réserve (`bruitages.md`) :
//! les variantes rangées viennent après les générées, dans l'ordre où
//! elles sont entrées, sans jamais en décaler une. Un fichier déjà là
//! n'est jamais écrasé : le rang avance tant que le nom est pris.
//!
//! **Un son refusé n'arrête pas le lot** : illisible, silencieux, trop
//! long ou d'une extension qui n'est pas du son, il est dit avec sa
//! raison, et les suivants sont rangés.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_timeline::Timecode;

use super::clean::{cleaned, decibels};
use super::decode::decoded;
use super::dsp::RATE;
use super::layout::AUDIO;
use super::{catalog, fill, layout, unwritable, wav, written};
use crate::domain::Error;

/// Ce qu'un rangement demande : le ffmpeg qui décode, la bibliothèque, le
/// nom des variantes et le délai de chaque décodage.
#[derive(Debug, Clone, Copy)]
pub struct Shelving<'a> {
    /// `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le rend.
    pub ffmpeg: &'a Path,
    /// Le dossier de la bibliothèque, `…/Bruitages`.
    pub library: &'a Path,
    /// Le nom sous lequel les sons se rangent : minuscules, chiffres et
    /// tirets ([`valid_name`]).
    pub name: &'a str,
    /// Au-delà, le décodage d'un son est tué et le son refusé.
    pub timeout: Duration,
}

/// Une variante rangée.
#[derive(Debug, Clone, PartialEq)]
pub struct Shelved {
    /// Le fichier source, tel que donné.
    pub source: PathBuf,
    /// Le fichier écrit dans la bibliothèque.
    pub file: PathBuf,
    /// Son rang parmi les variantes du nom, à partir de 1, celui que
    /// `variant` compte.
    pub variant: usize,
    /// Sa durée, silences coupés.
    pub duration: Timecode,
    /// La crête de la source, en dBFS, avant d'être ramenée à -1 dBFS.
    pub peak_db: f64,
}

/// Un fichier refusé, et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declined {
    /// Le fichier, tel que donné.
    pub source: PathBuf,
    /// La raison, en français, sans chemin.
    pub reason: String,
}

/// Ce qu'un rangement a fait.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShelfReport {
    /// Les variantes écrites, dans l'ordre des fichiers donnés.
    pub shelved: Vec<Shelved>,
    /// Les fichiers refusés, dans le même ordre.
    pub declined: Vec<Declined>,
}

/// Vrai si `name` peut nommer un bruitage : 1 à 64 minuscules ASCII,
/// chiffres ou tirets, commençant par une lettre ou un chiffre.
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let allowed = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-';
    (1..=64).contains(&bytes.len())
        && bytes.iter().all(allowed)
        && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
}

/// Les fichiers de `dir` à ranger, triés par nom : ses entrées non
/// cachées, sans descendre dans ses dossiers.
///
/// # Errors
///
/// [`Error::NotFound`] si `dir` n'existe pas, [`Error::Unsupported`] si ce
/// n'est pas un dossier, [`Error::Unreadable`] s'il ne se lit pas.
pub fn sources(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    if !dir.exists() {
        return Err(Error::NotFound {
            path: dir.to_path_buf(),
        });
    }
    if !dir.is_dir() {
        return Err(Error::Unsupported {
            path: dir.to_path_buf(),
            reason: "pas un dossier".to_owned(),
        });
    }
    let mut files = layout::visible(dir)?;
    files.sort();
    Ok(files)
}

/// Range `files` sous `request.name`, la bibliothèque d'abord remplie de
/// ses sons générés, pour que les rangs rendus ne bougent plus.
///
/// # Errors
///
/// [`Error::Unsupported`] d'un nom que [`valid_name`] refuse ;
/// [`Error::Unwritable`] si la bibliothèque ne s'écrit pas ;
/// [`Error::Unreadable`] si elle ne se relit pas. Un fichier refusé n'est
/// pas une erreur : il est dans [`ShelfReport::declined`].
pub fn shelve(request: &Shelving<'_>, files: &[PathBuf]) -> Result<ShelfReport, Error> {
    let folder = request.library.join(request.name);
    if !valid_name(request.name) {
        return Err(Error::Unsupported {
            path: folder,
            reason: "nom : minuscules, chiffres et tirets".to_owned(),
        });
    }
    fill(request.library)?;
    fs::create_dir_all(&folder).map_err(unwritable(&folder))?;
    let mut rank = next_rank(&folder, request.name)?;
    let mut report = ShelfReport::default();
    let mut kept = Vec::new();
    for source in files {
        match prepared(request, source) {
            Ok((bytes, duration, peak_db)) => {
                let file = free(&folder, request.name, &mut rank, source);
                written(&file, &bytes)?;
                kept.push((source.clone(), file, duration, peak_db));
            }
            Err(reason) => report.declined.push(Declined {
                source: source.clone(),
                reason,
            }),
        }
    }
    report.shelved = ranked(request, kept)?;
    Ok(report)
}

/// Les octets du WAV rangé de `source`, sa durée et sa crête d'origine ;
/// la raison de son refus sinon.
fn prepared(request: &Shelving<'_>, source: &Path) -> Result<(Vec<u8>, Timecode, f64), String> {
    if source.is_dir() {
        return Err("un dossier : non parcouru".to_owned());
    }
    let extension = source
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !AUDIO.contains(&extension.as_str()) {
        return Err(format!("pas un son (extension « {extension} »)"));
    }
    let sound = decoded(request.ffmpeg, source, request.timeout)?;
    let kept = cleaned(&sound.samples, sound.channels).ok_or("silencieux")?;
    let channels = u16::try_from(sound.channels).unwrap_or(1);
    let frames = i64::try_from(kept.frames).unwrap_or(i64::MAX);
    let duration = Timecode::new(frames, RATE).unwrap_or(Timecode::ZERO);
    let bytes = wav::interleaved(&kept.pcm, channels);
    Ok((bytes, duration, decibels(kept.peak)))
}

/// Les variantes écrites, chacune avec son rang parmi celles du nom.
fn ranked(
    request: &Shelving<'_>,
    kept: Vec<(PathBuf, PathBuf, Timecode, f64)>,
) -> Result<Vec<Shelved>, Error> {
    let sounds = catalog(request.library)?;
    let variants = sounds
        .iter()
        .find(|sound| sound.name == request.name)
        .map(|sound| sound.variants.as_slice())
        .unwrap_or_default();
    Ok(kept
        .into_iter()
        .map(|(source, file, duration, peak_db)| Shelved {
            variant: variants
                .iter()
                .position(|v| *v == file)
                .map_or(0, |i| i + 1),
            source,
            file,
            duration,
            peak_db,
        })
        .collect())
}

/// Le rang qui suit le plus grand des variantes rangées sous `name`.
fn next_rank(folder: &Path, name: &str) -> Result<u32, Error> {
    let prefix = format!("{name}-");
    let highest = layout::visible(folder)?
        .iter()
        .filter_map(|path| {
            let stem = path.file_stem()?.to_string_lossy().into_owned();
            let (rank, _) = stem.strip_prefix(&prefix)?.split_once('-')?;
            rank.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    Ok(highest.saturating_add(1))
}

/// Un chemin libre pour `source` dans `folder`, au rang `rank` ou après,
/// qui avance au suivant.
fn free(folder: &Path, name: &str, rank: &mut u32, source: &Path) -> PathBuf {
    let slug = slug(&source.file_stem().unwrap_or_default().to_string_lossy());
    loop {
        let path = folder.join(format!("{name}-{rank:03}-{slug}.wav"));
        *rank = rank.saturating_add(1);
        if !path.exists() {
            return path;
        }
    }
}

/// `stem` en minuscules sans accent, chiffres et tirets, 40 caractères au
/// plus ; `son` s'il n'en reste rien.
fn slug(stem: &str) -> String {
    let folded: String = stem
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
    let joined = folded.split_whitespace().collect::<Vec<_>>().join("-");
    let short: String = joined.chars().take(40).collect();
    let short = short.trim_end_matches('-');
    if short.is_empty() {
        "son".to_owned()
    } else {
        short.to_owned()
    }
}
