//! `audio_edit` et son op `master_set` (SV-475) : la cible de sonie et le
//! plafond de crête du projet, posés en un appel.
//!
//! **Sous `audio_edit`, et non en outil à lui** : le catalogue de l'ADR
//! 0007 est arrêté à trente noms, et un trente-et-unième demanderait de
//! l'amender. Le domaine `audio` y a sa place, `audio_edit`, que SV-146
//! destinait au mix ; `master_set` en est la première op.
//!
//! **Un appel remplace les essais de volume.** Pour atteindre −14 LUFS,
//! un agent réglait chaque piste, rendait, contrôlait, et recommençait.
//! Le master pose la cible une fois ; l'export mesure le mix et la tient
//! (`render/ffmpeg/master.rs`), la fenêtre fait entendre le même gain, et
//! le contrôle du mix mesure après lui.
//!
//! **L'appel écrit le master entier** : un champ absent n'a pas de cible,
//! et `{}` retire le master. Une valeur se lit au dixième, comme la
//! mesure l'écrit.

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::Master;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

/// Le nom de l'outil (ADR 0007, `domaine_action`).
const AUDIO_EDIT: &str = "audio_edit";

const DESCRIPTION: &str = "Règle le son du projet ouvert. op master_set : pose le master : la sonie intégrée que l'export \
    vise (lufs, de -40 à -5 LUFS) et le plafond de crête vraie que son limiteur tient \
    (true_peak, de -20 à 0 dBTP), au dixième. Un champ absent n'a pas de cible ; {} retire le \
    master. L'export mesure le mix entier, pose le gain qui l'amène à la cible à ±0,5 LU, puis \
    un limiteur à anticipation sous le plafond : régler le volume des pistes pour atteindre une \
    sonie n'est plus nécessaire. La lecture de la fenêtre fait entendre le même gain, et \
    timeline_inspect checks mesure le son après master. Pour TikTok, Reels et Shorts : \
    {\"op\": \"master_set\", \"lufs\": -14, \"true_peak\": -1}. Rend le master posé ; se défait par timeline_undo. \
    Refusé si aucun projet n'est ouvert.";

/// Les op d'`audio_edit`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum AudioOp {
    /// Le master du projet : sa cible de sonie et son plafond de crête.
    MasterSet,
}

/// Paramètres d'`audio_edit`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AudioParams {
    /// L'opération : `master_set`.
    op: AudioOp,
    /// La sonie intégrée visée, en LUFS, de −40 à −5 ; absente, aucune.
    #[serde(default)]
    #[schemars(range(min = -40, max = -5))]
    lufs: Option<f64>,
    /// Le plafond de crête vraie, en dBTP, de −20 à 0 ; absent, aucun
    /// limiteur.
    #[serde(default)]
    #[schemars(range(min = -20, max = 0))]
    true_peak: Option<f64>,
}

impl AudioParams {
    /// Le master demandé.
    ///
    /// # Errors
    ///
    /// `invalid_params` pour une valeur hors de ses bornes.
    fn master(&self) -> Result<Master, ToolError> {
        let lufs = self.lufs.map(|lufs| tenths(lufs, "lufs")).transpose()?;
        let peak = self
            .true_peak
            .map(|peak| tenths(peak, "true_peak"))
            .transpose()?;
        Master::new(lufs, peak).map_err(|refused| {
            tool_error(INVALID_PARAMS, refused.to_string())
                .with_details(json!({ "parameter": refused.what }))
        })
    }
}

/// `value` en dixièmes entiers, au plus proche.
fn tenths(value: f64, parameter: &str) -> Result<i32, ToolError> {
    let scaled = (value * 10.0).round();
    if !scaled.is_finite() || scaled.abs() > 10_000.0 {
        return Err(tool_error(
            INVALID_PARAMS,
            format!("{parameter} : {value} n'est pas un niveau"),
        )
        .with_details(json!({ "parameter": parameter })));
    }
    // Borné à ±10 000 juste au-dessus : la conversion n'a rien à tronquer.
    #[expect(clippy::cast_possible_truncation, reason = "borné")]
    Ok(scaled as i32)
}

/// Le master tel que les réponses l'écrivent : en LUFS et en dBTP,
/// `null` pour ce qui n'a pas de cible.
pub(crate) fn written(master: Master) -> Value {
    let decimal = |tenths: i32| f64::from(tenths) / 10.0;
    json!({
        "lufs": master.lufs().map(decimal),
        "true_peak": master.true_peak().map(decimal),
    })
}

/// La route de l'outil.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres ne se génère pas.
pub(super) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![ToolRoute::new(
        described_tool::<AudioParams>(AUDIO_EDIT, DESCRIPTION)?,
        SvarogServer::audio_edit,
    )])
}

impl SvarogServer {
    /// `audio_edit` : le master du projet ouvert, défaisable.
    fn audio_edit(
        &self,
        Parameters(params): Parameters<AudioParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        let AudioOp::MasterSet = params.op;
        let master = params.master()?;
        let mut service = self.project()?;
        let rank = service
            .command(|editor| {
                editor.set_master(master)?;
                Ok(crate::tools::rank(editor))
            })
            .map_err(ToolError::from)?;
        let mut fields = rank;
        fields.insert("master".to_owned(), written(master));
        Ok(CallToolResult::structured(Value::Object(fields)))
    }
}
