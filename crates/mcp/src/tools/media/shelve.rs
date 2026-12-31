//! `media_import {sfx_library: {dir, name}}` (SV-489) : les sons d'un
//! dossier rangés dans la bibliothèque de bruitages, comme variantes d'un
//! nom, que `timeline_edit {op: "add_sfx", name, variant}` pose ensuite
//! comme un son généré.
//!
//! **Pas un outil de plus** (ADR 0007, trente noms) : ranger, c'est
//! importer dans la bibliothèque plutôt que dans le projet. La forme suit
//! `generate`, l'autre source qui remplace `path` : un objet à lui, exclusif
//! de `path` et de `generate`. Rien n'entre au projet, aucun n'est requis,
//! et les champs de la pose (`track`, `at`, `cuts`, `snap`) n'y servent pas.
//!
//! **Sous la garde des racines** : le dossier est jugé avant d'être lu, et
//! chacun de ses fichiers l'est encore, un lien pouvant sortir des racines ;
//! un fichier dehors est refusé sans être ouvert. Le dossier n'est que lu
//! (`svarog_media::sfx::shelve`).
//!
//! **Hors de l'exécuteur** : un ffmpeg par son, en série.

use std::path::PathBuf;

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_media::sfx::{self, ShelfReport};

use super::params::{ImportParams, refused};
use crate::error::adapter::{INVALID_PARAMS, SFX_UNAVAILABLE};
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;
use crate::tools::paths::{self, ToolPath};

/// Combien de fichiers un dossier rangé porte au plus : deux cents lignes
/// de réponse tiennent sous ses 64 Kio.
const MAX_FILES: usize = 200;

/// Un dossier de sons à ranger sous un nom.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ShelfParams {
    /// Le dossier des sons : absolu, sous une racine autorisée, 200
    /// fichiers au plus. Chacun de ses fichiers son (wav, flac, mp3, ogg,
    /// opus, m4a, aif) devient une variante, silences de début et de fin
    /// coupés, crête ramenée à -1 dBFS ; ses sous-dossiers ne sont pas
    /// parcourus. Il n'est que lu.
    dir: ToolPath,
    /// Le nom du bruitage : minuscules, chiffres et tirets (`impact`,
    /// `porte-bois`). Un nom qui existe reçoit les variantes à la suite des
    /// siennes, sans rien écraser.
    name: String,
}

impl SvarogServer {
    /// L'appel `sfx_library` de `params`, qui le porte.
    pub(super) async fn sfx_shelved(
        &self,
        params: &mut ImportParams,
    ) -> Result<Value, ToolFailure> {
        let asked = stray(params)?;
        let library = self.sfx().cloned().ok_or_else(|| {
            tool_error(
                SFX_UNAVAILABLE,
                "ce serveur n'a pas de bibliothèque de bruitages",
            )
        })?;
        if !sfx::valid_name(&asked.name) {
            let message = "sfx_library.name : minuscules, chiffres et tirets, 64 au plus";
            return Err(refused(INVALID_PARAMS, message, "sfx_library.name").into());
        }
        let dir = paths::checked(&asked.dir, self.roots(), "sfx_library.dir")?;
        let files = sfx::sources(dir.as_path()).map_err(ToolError::from)?;
        if files.len() > MAX_FILES {
            let message = format!("sfx_library.dir : {MAX_FILES} fichiers au plus par appel");
            return Err(refused(INVALID_PARAMS, message, "sfx_library.dir").into());
        }
        let (inside, outside): (Vec<PathBuf>, Vec<PathBuf>) = files
            .into_iter()
            .partition(|file| self.roots().admits(file));
        let name = asked.name.clone();
        let report = off_the_executor(move || library.shelve(&name, &inside)).await?;
        Ok(answer(&asked.name, &report, &outside))
    }
}

/// L'objet `sfx_library` de `params`, seul : ni autre source, ni pose.
fn stray(params: &mut ImportParams) -> Result<ShelfParams, ToolError> {
    let others = [
        ("path", params.path.is_some()),
        ("generate", params.generate.is_some()),
        ("frame_rate", params.frame_rate.is_some()),
        ("track", params.track.is_some()),
        ("at", params.at.is_some()),
        ("cuts", params.cuts.is_some()),
        ("snap", params.snap.is_some()),
    ];
    if let Some((name, _)) = others.into_iter().find(|(_, given)| *given) {
        let message = format!("{name} : ne sert pas avec sfx_library, qui range sans importer");
        return Err(refused(INVALID_PARAMS, message, name));
    }
    params
        .sfx_library
        .take()
        .ok_or_else(|| refused(INVALID_PARAMS, "sfx_library absent", "sfx_library"))
}

/// La réponse : chaque variante rangée, son rang, sa durée et la crête de
/// sa source ; chaque fichier refusé et pourquoi. Des noms de fichiers,
/// jamais un chemin.
fn answer(name: &str, report: &ShelfReport, outside: &[PathBuf]) -> Value {
    let shelved: Vec<Value> = report
        .shelved
        .iter()
        .map(|kept| {
            json!({
                "variant": kept.variant,
                "file_name": file_name(&kept.file),
                "source_file": file_name(&kept.source),
                "duration": kept.duration,
                "duration_display": kept.duration.to_string(),
                "source_peak_db": (kept.peak_db * 10.0).round() / 10.0,
            })
        })
        .collect();
    let declined = report
        .declined
        .iter()
        .map(|refused| (file_name(&refused.source), refused.reason.as_str()))
        .chain(
            outside
                .iter()
                .map(|file| (file_name(file), "hors des racines autorisées")),
        )
        .map(|(file, reason)| json!({ "source_file": file, "reason": reason }));
    json!({
        "name": name,
        "shelved": shelved,
        "declined": declined.collect::<Vec<Value>>(),
    })
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
