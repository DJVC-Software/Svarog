//! `add_sfx` (SV-476) : poser un bruitage de la bibliothèque par son nom.
//!
//! Ce n'est pas une opération du domaine : c'est `overwrite` d'un fichier
//! que la bibliothèque a choisi, sur la piste « Bruitages » — créée avant
//! lui, dans le même pas d'historique, si elle manque. `timeline_edit` la
//! réécrit donc avant de la lire (`sfx.rs`), et `op()` ne la voit jamais.

use std::path::Path;

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::error::adapter::{INVALID_PARAMS, SFX_UNAVAILABLE};
use crate::error::{ToolError, tool_error};
use crate::tools::rhythm::SnapTo;

use super::EditParams;

/// Le nom de la piste des bruitages, que la fenêtre range sous le même
/// nom (`Shelf::Effects`).
pub(in crate::tools::timeline::edit) const TRACK: &str = "Bruitages";

/// Paramètres de `add_sfx`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct AddSfxParams {
    /// Nom du bruitage : `whoosh`, `swoosh`, `boom`, `impact`, `thud`,
    /// `pop`, `click`, `boing`, `sizzle`, `rumble`, `riser`, `downlifter`,
    /// `ding`, `glitch`, `scratch`, ou un nom que l'utilisateur a ajouté ;
    /// `media_list {library: "sfx"}` les liste avec leurs variantes.
    name: String,
    /// Instant où le bruitage commence ; ce qu'il recouvre sur la piste
    /// « Bruitages » est rogné ou retiré. Même écritures que `overwrite`.
    at: String,
    /// Rang de la variante, à partir de 1. Sans lui, la variante est tirée
    /// de `name` et de `at` : le même appel pose toujours la même.
    #[serde(default)]
    variant: Option<u32>,
    /// Arrondit `at` à la trame (`frame`) ou l'aimante sur la musique
    /// (`beat`, `bar`, `drop`), comme `overwrite`.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Le clip de musique dont `snap` lit les repères, comme `overwrite`.
    #[serde(default)]
    music_clip_id: Option<String>,
    /// Volume du clip, comme `overwrite` ; `100` par défaut. Pas avec
    /// `gain_db`.
    #[serde(default)]
    volume: Option<u16>,
    /// Gain du clip en dB, de -60 à +12 : `-6` le pose à moitié moins
    /// fort. Pas avec `volume`.
    #[serde(default)]
    gain_db: Option<f64>,
}

impl AddSfxParams {
    /// Le nom demandé.
    pub(in crate::tools::timeline::edit) fn name(&self) -> &str {
        &self.name
    }

    /// L'instant, tel qu'écrit.
    pub(in crate::tools::timeline::edit) fn at(&self) -> &str {
        &self.at
    }

    /// Le rang demandé, s'il y en a un.
    pub(in crate::tools::timeline::edit) fn variant(&self) -> Option<u32> {
        self.variant
    }

    /// L'appel que `add_sfx` est, une fois `file` choisi : `overwrite` sur
    /// la piste « Bruitages », précédé de sa création si elle manque.
    ///
    /// # Errors
    ///
    /// Ceux d'[`Self::overwrite`] ; `invalid_params` si la réécriture ne
    /// tient pas dans le schéma.
    pub(in crate::tools::timeline::edit) fn rewritten(
        self,
        file: &Path,
        track_exists: bool,
    ) -> Result<EditParams, ToolError> {
        let overwrite = Value::Object(self.overwrite(file)?);
        let call = if track_exists {
            overwrite
        } else {
            let added = json!({ "op": "add_track", "kind": "audio", "name": TRACK });
            json!({ "op": "batch", "ops": [added, overwrite] })
        };
        serde_json::from_value::<EditParams>(call)
            .map_err(|why| tool_error(INVALID_PARAMS, format!("add_sfx : {why}")))
    }

    /// L'`overwrite` de `file` sur la piste « Bruitages », écrit comme un
    /// élément de lot.
    ///
    /// # Errors
    ///
    /// `sfx_unavailable` d'un chemin qui n'est pas du texte ;
    /// `invalid_params` de `volume` et `gain_db` ensemble, ou d'un gain
    /// hors bornes.
    pub(in crate::tools::timeline::edit) fn overwrite(
        &self,
        file: &Path,
    ) -> Result<Map<String, Value>, ToolError> {
        let path = file
            .to_str()
            .ok_or_else(|| tool_error(SFX_UNAVAILABLE, "chemin de bruitage illisible"))?;
        let volume = match (self.volume, self.gain_db) {
            (Some(_), Some(_)) => {
                let both = "add_sfx : volume ou gain_db, pas les deux";
                return Err(tool_error(INVALID_PARAMS, both)
                    .with_details(json!({ "parameter": "gain_db" })));
            }
            (volume, None) => volume,
            (None, Some(db)) => Some(percent(db)?),
        };
        let mut overwrite = Map::new();
        for (key, value) in [
            ("op", json!("overwrite")),
            ("track", json!(TRACK)),
            ("at", json!(self.at)),
            ("source", json!({ "path": path })),
            ("snap", json!(self.snap)),
            ("music_clip_id", json!(self.music_clip_id)),
            ("volume", json!(volume)),
        ] {
            if !value.is_null() {
                overwrite.insert(key.to_owned(), value);
            }
        }
        Ok(overwrite)
    }
}

/// Le volume, en centièmes, d'un gain de `db` décibels.
///
/// # Errors
///
/// `invalid_params` hors de -60 à +12 dB, ce que le volume d'un clip
/// porte (quatre fois l'amplitude au plus).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "borné juste avant : de 0 à 398 centièmes"
)]
fn percent(db: f64) -> Result<u16, ToolError> {
    if !(-60.0..=12.0).contains(&db) {
        return Err(
            tool_error(INVALID_PARAMS, format!("gain_db {db} hors de -60 à 12"))
                .with_details(json!({ "parameter": "gain_db", "minimum": -60, "maximum": 12 })),
        );
    }
    Ok((100.0 * 10_f64.powf(db / 20.0)).round() as u16)
}

/// Le refus d'un `add_sfx` lu sans avoir été réécrit : `timeline_edit`
/// le réécrit avant toute lecture, seul ou dans un lot ; ce chemin ne sert
/// qu'à une lecture qui l'oublierait.
pub(in crate::tools::timeline::edit) fn unresolved() -> ToolError {
    tool_error(INVALID_PARAMS, "add_sfx : bruitage non résolu en fichier")
}

/// Le refus d'un `add_sfx` dans un lot sans piste « Bruitages » : la créer
/// dans le même lot ne suffit pas, un lot ne nomme pas ce qu'il crée.
pub(in crate::tools::timeline::edit) fn trackless() -> ToolError {
    tool_error(
        INVALID_PARAMS,
        "add_sfx dans un lot demande la piste « Bruitages » : posez le premier add_sfx seul, \
         qui la crée, ou créez-la (add_track) dans un appel d'avant",
    )
    .with_details(json!({ "track": TRACK }))
}
