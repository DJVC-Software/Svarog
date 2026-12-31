//! La bibliothèque de bruitages que `timeline_edit {op: "add_sfx"}` lit
//! (SV-476) : où elle vit, quel fichier un nom et un instant désignent, et
//! la copie qui le range à côté du projet.
//!
//! **Le fichier voyage avec le projet.** Un bruitage posé est copié sous
//! `bruitages/`, à côté du fichier de projet, avant d'être importé — comme
//! une voix sous `voix/` (`tools/speech/shelf.rs`). Importé depuis la
//! bibliothèque, il serait hors des racines que le serveur déclare, et le
//! projet rouvert ailleurs ne le retrouverait pas.
//!
//! **Le tirage est un calcul.** Sans `variant`, le rang vient d'une somme de
//! contrôle du nom et de l'instant : même appel, même variante, d'une
//! session à l'autre ; deux instants différents, des variantes qui
//! changent, pour que dix « whoosh » de suite ne sonnent pas pareil.
//!
//! **De vrais sons s'y rangent** (SV-489, `media_import {sfx_library}`) :
//! décodés par le ffmpeg que le binaire a câblé, chacun en une minute au
//! plus.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use svarog_media::sfx::{self, ShelfReport, Shelving, Sound};

use crate::error::adapter::{SFX_UNAVAILABLE, UNKNOWN_SFX};
use crate::error::{ToolError, tool_error};

/// Le dossier, sous le projet, où les bruitages posés sont rangés.
pub(crate) const DIR: &str = "bruitages";

/// Le délai du décodage d'un son rangé : deux minutes de son, au plus,
/// se décodent en secondes.
const DECODE_TIMEOUT: Duration = Duration::from_secs(60);

/// La bibliothèque de bruitages : son dossier, rempli au premier usage
/// par la génération du moteur (`svarog_media::sfx`).
#[derive(Debug, Clone)]
pub struct SfxLibrary {
    dir: PathBuf,
    ffmpeg: PathBuf,
}

impl SfxLibrary {
    /// La bibliothèque rangée sous `dir` ; rien n'est lu ni écrit avant le
    /// premier bruitage demandé.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            ffmpeg: PathBuf::from("ffmpeg"),
        }
    }

    /// La même bibliothèque, qui décode les sons à ranger par `ffmpeg` au
    /// lieu de celui du `PATH`.
    #[must_use]
    pub fn with_ffmpeg(mut self, ffmpeg: PathBuf) -> Self {
        self.ffmpeg = ffmpeg;
        self
    }

    /// `files` rangés comme variantes de `name` (SV-489).
    ///
    /// # Errors
    ///
    /// `sfx_unavailable` si la bibliothèque ne s'écrit ni ne se relit.
    pub(crate) fn shelve(&self, name: &str, files: &[PathBuf]) -> Result<ShelfReport, ToolError> {
        let request = Shelving {
            ffmpeg: &self.ffmpeg,
            library: &self.dir,
            name,
            timeout: DECODE_TIMEOUT,
        };
        sfx::shelve(&request, files).map_err(|why| {
            tool_error(
                SFX_UNAVAILABLE,
                format!("bibliothèque de bruitages : {why}"),
            )
        })
    }

    /// Les noms et leurs variantes, le dossier rempli s'il ne l'est pas.
    ///
    /// # Errors
    ///
    /// `sfx_unavailable` si le dossier ne s'écrit ni ne se lit.
    pub(crate) fn sounds(&self) -> Result<Vec<Sound>, ToolError> {
        let unavailable = |why: svarog_media::Error| {
            tool_error(
                SFX_UNAVAILABLE,
                format!("bibliothèque de bruitages : {why}"),
            )
        };
        sfx::fill(&self.dir).map_err(unavailable)?;
        sfx::catalog(&self.dir).map_err(unavailable)
    }

    /// Le dossier de la bibliothèque, que `media_list` nomme.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Le fichier du bruitage `name` : la variante `variant` (à partir de 1)
    /// ou, sans elle, celle que `at` tire.
    ///
    /// # Errors
    ///
    /// `unknown_sfx` d'un nom ou d'un rang que la bibliothèque ne porte pas,
    /// avec ce qu'elle porte ; `sfx_unavailable` si elle ne se remplit pas.
    pub(crate) fn pick(
        &self,
        name: &str,
        variant: Option<u32>,
        at: &str,
    ) -> Result<PathBuf, ToolError> {
        let sounds = self.sounds()?;
        let Some(sound) = sounds.iter().find(|sound| sound.name == name) else {
            let available: Vec<&str> = sounds.iter().map(|sound| sound.name.as_str()).collect();
            return Err(tool_error(
                UNKNOWN_SFX,
                format!(
                    "bruitage « {name} » inconnu ; connus : {}",
                    available.join(", ")
                ),
            )
            .with_details(json!({ "name": name, "available": available })));
        };
        let count = sound.variants.len();
        let index = match variant {
            Some(rank) => usize::try_from(rank)
                .ok()
                .and_then(|rank| rank.checked_sub(1))
                .filter(|index| *index < count)
                .ok_or_else(|| {
                    tool_error(
                        UNKNOWN_SFX,
                        format!("« {name} » a {count} variantes, pas la {rank}"),
                    )
                    .with_details(json!({ "name": name, "variants": count }))
                })?,
            None => drawn(name, at) % count,
        };
        sound
            .variants
            .get(index)
            .cloned()
            .ok_or_else(|| tool_error(UNKNOWN_SFX, "variante introuvable"))
    }
}

/// Une somme de contrôle (FNV-1a) du nom et de l'instant tels qu'écrits.
fn drawn(name: &str, at: &str) -> usize {
    let hash = name
        .bytes()
        .chain(std::iter::once(0))
        .chain(at.bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    // Un rang n'a pas besoin des bits hauts, et `usize` peut en avoir 32.
    usize::try_from(hash >> 32).unwrap_or_default()
}

/// Copie `file`, une variante de `name`, sous `dir`, et rend la copie ;
/// un fichier déjà là, de même contenu, n'est pas recopié.
///
/// La copie porte le nom en tête : deux sons déposés sous le même nom de
/// fichier dans deux dossiers (`boom/grave.wav`, `thud/grave.wav`) ne
/// s'écrasent pas à côté du projet.
///
/// # Errors
///
/// `sfx_unavailable` si le dossier ou la copie ne s'écrit pas.
pub(crate) fn copied(file: &Path, name: &str, dir: &Path) -> Result<PathBuf, ToolError> {
    let unavailable =
        |why: std::io::Error| tool_error(SFX_UNAVAILABLE, format!("ranger le bruitage : {why}"));
    let file_name = file
        .file_name()
        .ok_or_else(|| tool_error(SFX_UNAVAILABLE, "bruitage sans nom de fichier"))?
        .to_string_lossy();
    fs::create_dir_all(dir).map_err(unavailable)?;
    let target = if file_name.starts_with(name) {
        dir.join(file_name.as_ref())
    } else {
        dir.join(format!("{name}-{file_name}"))
    };
    let same = fs::read(&target).ok().zip(fs::read(file).ok());
    if same.is_none_or(|(there, here)| there != here) {
        fs::copy(file, &target).map_err(unavailable)?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests;
