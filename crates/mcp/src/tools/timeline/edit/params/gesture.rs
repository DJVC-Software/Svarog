//! Les trois gestes de SV-274 : `split_all`, `ripple_delete_clips`,
//! `lift_clips`. Chacun joue plusieurs opérations du domaine en un seul pas
//! d'historique : un `timeline_undo` le défait entier et rend dans
//! `undone` le mot de son `op`, une fois, quel que soit le nombre de
//! pistes coupées ou de clips retirés.
//!
//! Rien des listes n'est jugé ici, comme pour `link` : une liste vide
//! n'écrit rien, et un clip nommé deux fois est refusé par le domaine au
//! second retrait (`unknown_clip`), après que le premier a écrit — le
//! refus n'écrit alors rien, sur aucun. Le schéma ne publie donc ni
//! `minItems` ni `uniqueItems`.
//!
//! **Sans `seen`** (SV-273). La garde ne vaut que pour un écart relatif,
//! que le client calcule d'après sa lecture : `trim`, `slip`, `slide`. Une
//! coupe à un instant absolu et un retrait par identifiant n'en portent
//! aucun, comme `split` et `ripple_delete` : un clip changé depuis la
//! lecture se coupe ou se retire tel qu'il est, et un clip retiré depuis
//! fait refuser le geste entier en `unknown_clip`.

use rmcp::schemars;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use svarog_timeline::{ClipId, Timecode, TrackId};

use crate::error::ToolError;
use crate::tools::{ids, time};

use super::Op;

/// Paramètres de `split_all`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SplitAllParams {
    /// Instant de la coupe : `"num/den"` ou `"HH:MM:SS.mmm"`. Un clip qui
    /// y commence ou y finit n'est pas coupé.
    at: String,
    /// Pistes à couper, formes décimales de leurs identifiants, dans
    /// l'ordre où les couper ; absent, toutes les non verrouillées, dans
    /// l'ordre d'empilement.
    #[serde(default)]
    track_ids: Option<Vec<String>>,
}

/// Paramètres de `ripple_delete_clips` et de `lift_clips`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct ClipsParams {
    /// Clips retirés, formes décimales de leurs identifiants, dans l'ordre
    /// du retrait, d'une ou de plusieurs pistes.
    clip_ids: Vec<String>,
}

/// Un geste dont chaque valeur a passé la frontière.
pub(in crate::tools::timeline::edit) enum Gesture {
    /// Couper à un instant les pistes nommées, ou, sans liste, toutes les
    /// non verrouillées, que l'adaptateur choisit (`edit/gesture.rs`).
    SplitAll(Option<Vec<TrackId>>, Timecode),
    /// Retirer des clips en refermant leurs trous.
    RippleDeleteClips(Vec<ClipId>),
    /// Retirer des clips en laissant leurs trous.
    LiftClips(Vec<ClipId>),
}

impl SplitAllParams {
    /// La coupe, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_time` sur l'instant ; `invalid_id` sur la première piste
    /// mal écrite.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let at = time::read(&self.at, "at")?;
        let tracks = self
            .track_ids
            .map(|written| all(&written, "track_ids"))
            .transpose()?;
        Ok(Op::Gesture(Gesture::SplitAll(tracks, at)))
    }
}

impl ClipsParams {
    /// Le retrait qui referme les trous, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le premier clip mal écrit.
    pub(in crate::tools::timeline::edit) fn ripple_delete(self) -> Result<Op, ToolError> {
        let clips = all(&self.clip_ids, "clip_ids")?;
        Ok(Op::Gesture(Gesture::RippleDeleteClips(clips)))
    }

    /// Le retrait qui laisse les trous, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le premier clip mal écrit.
    pub(in crate::tools::timeline::edit) fn lift(self) -> Result<Op, ToolError> {
        let clips = all(&self.clip_ids, "clip_ids")?;
        Ok(Op::Gesture(Gesture::LiftClips(clips)))
    }
}

/// Les identifiants que `written` écrit, dans l'ordre reçu, sous le nom
/// de paramètre `parameter`.
///
/// # Errors
///
/// `invalid_id` sur le premier mal écrit.
fn all<T: DeserializeOwned>(
    written: &[String],
    parameter: &'static str,
) -> Result<Vec<T>, ToolError> {
    written
        .iter()
        .map(|text| ids::read(text, parameter))
        .collect()
}
