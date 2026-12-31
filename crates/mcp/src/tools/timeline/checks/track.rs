//! Le fichier de suivi d'un sujet (SV-486) : ce que Blender écrit, image
//! par image, du cadre de chaque sujet projeté par la caméra.
//!
//! ```json
//! {"fps": 24, "width": 1080, "height": 1920, "frames": [
//!   {"f": 0, "boxes": [{"id": "tete", "x": 41.2, "y": 22.5, "w": 18.3, "h": 10.4}]},
//!   {"f": 1, "boxes": []}]}
//! ```
//!
//! **En pour cent de l'image, depuis le coin haut gauche** : `x` et `y` le
//! coin haut gauche de la boîte, `w` et `h` sa taille. `f` compte les
//! images depuis le début du fichier vidéo, à `fps` images par seconde ;
//! une image absente, ou `boxes: []`, ne montre aucun sujet. `width` et
//! `height` disent la taille du rendu, que rien ne relit : les boîtes sont
//! en pour cent.
//!
//! **Une boîte s'élargit au pour cent entier** : ses bords vont au pour
//! cent qui la contient, si bien qu'un texte qui évite la boîte arrondie
//! évite la vraie.
//!
//! **Le fichier est relu à chaque appel** : un suivi que Blender réécrit
//! compte dès l'appel suivant, sans rien garder d'une lecture à l'autre.
//!
//! **Deux lectures du même fichier** : [`read`] en tire les boîtes à
//! éviter (SV-486), [`centers`] le centre exact de chaque sujet, que le
//! recadrage suit (SV-487). Les deux jugent la forme et les bornes de la
//! même façon, et nomment chacune le paramètre qui a porté le chemin.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{Area, Timecode};

use crate::error::adapter::{INVALID_TRACK_FILE, TRACK_OUT_OF_BOUNDS};
use crate::error::{ToolError, tool_error};

/// Le paramètre que les refus de [`read`] nomment.
const PARAMETER: &str = "avoid.track_file";

/// Ce qu'on tolère au-delà de 100 % : l'arrondi d'un flottant de Blender.
const SLACK: f64 = 1e-6;

/// Le fichier tel qu'il s'écrit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    fps: f64,
    // Lus pour être admis, jamais relus : les boîtes sont en pour cent.
    #[serde(default, rename = "width")]
    _width: Option<u32>,
    #[serde(default, rename = "height")]
    _height: Option<u32>,
    frames: Vec<WrittenFrame>,
}

/// Une image du fichier.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenFrame {
    f: u64,
    boxes: Vec<WrittenBox>,
}

/// Une boîte d'une image.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenBox {
    #[serde(default)]
    id: Option<String>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Un suivi lu : la durée d'une image, et les boîtes de chacune.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Track {
    /// Une image dure `1 / fps` : `fps` en secondes rationnelles.
    pub(super) fps: Timecode,
    /// Les images qui montrent un sujet, et ses boîtes.
    pub(super) frames: Vec<(u64, Vec<Area>)>,
}

/// Le suivi du fichier `path`.
///
/// # Errors
///
/// `invalid_track_file` si le fichier ne se lit pas ou n'a pas la forme
/// documentée ; `track_out_of_bounds` si une boîte sort de l'image.
pub(super) fn read(path: &Path) -> Result<Track, ToolError> {
    let written = parsed(path, PARAMETER)?;
    let fps = rate(written.fps, PARAMETER)?;
    let mut frames = Vec::new();
    for frame in written.frames {
        let areas = frame
            .boxes
            .iter()
            .enumerate()
            .map(|(rank, written)| area(written, (frame.f, rank), PARAMETER))
            .collect::<Result<Vec<_>, _>>()?;
        if !areas.is_empty() {
            frames.push((frame.f, areas));
        }
    }
    Ok(Track { fps, frames })
}

/// Un sujet d'une image, tel que le recadrage le suit : son nom, et son
/// centre exact en pour cent de l'image, depuis le coin haut gauche.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::tools::timeline) struct Center {
    /// Le nom que le fichier lui donne, s'il en a un.
    pub(in crate::tools::timeline) id: Option<String>,
    /// Le centre, de gauche à droite.
    pub(in crate::tools::timeline) x: f64,
    /// Le centre, de haut en bas.
    pub(in crate::tools::timeline) y: f64,
}

/// Les centres d'un suivi : la cadence du fichier, et les sujets de
/// chaque image qui en montre.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::tools::timeline) struct Centers {
    /// Les images par seconde du fichier, en secondes rationnelles.
    pub(in crate::tools::timeline) fps: Timecode,
    /// Les sujets de chaque image, dans l'ordre du fichier.
    pub(in crate::tools::timeline) frames: BTreeMap<u64, Vec<Center>>,
}

/// Les centres des sujets du fichier `path`, ses refus au nom de
/// `parameter`.
///
/// # Errors
///
/// Ceux de [`read`].
pub(in crate::tools::timeline) fn centers(
    path: &Path,
    parameter: &'static str,
) -> Result<Centers, ToolError> {
    let written = parsed(path, parameter)?;
    let fps = rate(written.fps, parameter)?;
    let mut frames = BTreeMap::new();
    for frame in written.frames {
        let mut subjects = Vec::with_capacity(frame.boxes.len());
        for (rank, written) in frame.boxes.into_iter().enumerate() {
            area(&written, (frame.f, rank), parameter)?;
            subjects.push(Center {
                x: written.x + written.w / 2.0,
                y: written.y + written.h / 2.0,
                id: written.id,
            });
        }
        if !subjects.is_empty() {
            frames.insert(frame.f, subjects);
        }
    }
    Ok(Centers { fps, frames })
}

/// Le fichier `path` lu dans sa forme, chaque image donnée une fois.
fn parsed(path: &Path, parameter: &'static str) -> Result<Written, ToolError> {
    let text = fs::read_to_string(path).map_err(|error| {
        let message = format!("le fichier ne se lit pas : {}", error.kind());
        refused(parameter, &message, None)
    })?;
    let written: Written = serde_json::from_str(&text)
        .map_err(|error| refused(parameter, &format!("forme inattendue : {error}"), None))?;
    let mut seen = BTreeSet::new();
    if let Some(twice) = written.frames.iter().find(|frame| !seen.insert(frame.f)) {
        return Err(refused(parameter, "image donnée deux fois", Some(twice.f)));
    }
    Ok(written)
}

/// `fps` en secondes rationnelles, au millième.
fn rate(fps: f64, parameter: &'static str) -> Result<Timecode, ToolError> {
    let message = "fps : un nombre d'images par seconde positif";
    let refusal = || refused(parameter, message, None);
    if !fps.is_finite() || fps <= 0.0 || fps > 1000.0 {
        return Err(refusal());
    }
    // Lu au millième, comme ffprobe écrit 23.976 : le nombre est borné
    // ci-dessus, la conversion ne déborde pas.
    let thousandths = format!("{fps:.3}");
    Timecode::from_decimal(&thousandths).map_err(|_| refusal())
}

/// La boîte `written`, de rang `rank` dans l'image `frame`, élargie au pour
/// cent entier ; son refus au nom de `parameter`.
fn area(
    written: &WrittenBox,
    (frame, rank): (u64, usize),
    parameter: &'static str,
) -> Result<Area, ToolError> {
    let WrittenBox { x, y, w, h, .. } = *written;
    let inside = [x, y, w, h]
        .iter()
        .all(|value| value.is_finite() && *value >= 0.0)
        && x + w <= 100.0 + SLACK
        && y + h <= 100.0 + SLACK;
    if !inside {
        let named = written.id.clone().unwrap_or_else(|| rank.to_string());
        return Err(tool_error(
            TRACK_OUT_OF_BOUNDS,
            format!("image {frame}, boîte « {named} » : hors de l'image (0 à 100 %)"),
        )
        .with_details(json!({ "parameter": parameter, "frame": frame, "box": named })));
    }
    let floor = |value: f64| clamp(value.floor());
    let ceil = |value: f64| clamp(value.ceil());
    let (left, top) = (floor(x), floor(y));
    Ok(Area {
        x: left,
        y: top,
        w: ceil(x + w) - left,
        h: ceil(y + h) - top,
    })
}

/// Un pour cent entier, gardé dans l'image.
fn clamp(value: f64) -> i64 {
    // Borné à 0..=100 juste avant : la conversion est exacte.
    #[expect(clippy::cast_possible_truncation, reason = "borné à 0..=100")]
    let percent = value.clamp(0.0, 100.0) as i64;
    percent
}

/// Le refus d'un fichier mal formé, l'image fautive nommée s'il y en a une.
#[cfg(test)]
fn invalid(message: &str, frame: Option<u64>) -> ToolError {
    refused(PARAMETER, message, frame)
}

/// Le refus d'un fichier mal formé, porté par `parameter`.
fn refused(parameter: &str, message: &str, frame: Option<u64>) -> ToolError {
    tool_error(INVALID_TRACK_FILE, format!("{parameter} : {message}"))
        .with_details(json!({ "parameter": parameter, "frame": frame }))
}

#[cfg(test)]
mod tests;
