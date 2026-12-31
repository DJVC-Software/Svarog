//! `media_analyze` (ADR 0007 § Nommage, SV-151) : l'analyse d'un média sans
//! l'écouter. Trois ops sont livrées : `waveform` (SV-395), dont la fenêtre
//! de montage dessine la forme d'onde dans les clips audio, `loudness`
//! (SV-414), la sonie EBU R128 que « Normaliser » lit, et `beats`
//! (SV-432, `beats.rs`), le rythme d'une musique, et `silences` (SV-429,
//! `silences.rs`), ce que « Couper les silences » propose, et `words`
//! (SV-451, `words.rs`), le temps de chaque mot dit ; `scenes` et
//! l'image PNG de la forme d'onde restent à SV-151, sous le même nom
//! d'outil.
//!
//! **La sonie ne passe pas par le cache** : elle se demande d'un clic, sur
//! la plage d'un clip, et ffmpeg la mesure en une ou deux secondes.
//!
//! **Les pics viennent du cache** (`MediaService::waveform`) : la clé est
//! l'empreinte du média, la plage et les seaux, et un second appel ne lance
//! rien.
//!
//! **Trois tableaux, pas des objets.** Un pic en objet pèse trois clés de
//! plus que ses trois nombres ; à 2 000 seaux, la réponse dépasserait les
//! 64 Kio de l'ADR 0007. Arrondis au millième de la pleine échelle, que
//! l'œil ne distingue pas, ils tiennent : au plus `-0.123,` sept octets
//! par nombre, 42 Kio à 2 000 seaux.

use std::num::NonZeroUsize;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_media::{Peak, Sampling};

use crate::error::adapter::INVALID_LIMIT;
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::server::SvarogServer;
use crate::tools::ids;
use crate::tools::timeline::RangeParams;
use crate::tools::words::Answer;

use super::beats::BeatsParams;
use super::silences::SilencesParams;
use super::structured;
use super::words::WordsParams;

/// Les seaux d'une forme d'onde qui n'en demande pas.
const DEFAULT_BUCKETS: u32 = 500;
/// Le plus de seaux qu'une réponse porte sous le plafond de l'ADR 0007.
const MAX_BUCKETS: u32 = 2_000;

pub(super) const DESCRIPTION: &str = "Analyse un média du projet ouvert sans l'écouter. \
    op waveform : ses pics audio (min, max, rms en pleine échelle, au millième) sur `range` ou \
    tout le média, en `buckets` seaux égaux ; refusé par `unsupported` pour un média sans son. \
    Lance ffmpeg la première fois, puis lit le cache. op loudness : sa sonie intégrée EBU R128 \
    (`integrated_lufs`, au dixième ; −70 pour un silence) et sa crête d'échantillon \
    (`peak_dbfs`, `null` pour un silence) sur `range` ou tout le média, mesurées à chaque \
    appel ; pour normaliser un clip à −14 LUFS, son volume devient \
    100 × 10^((−14 − integrated_lufs) / 20). op beats : le rythme d'une musique — `bpm` (au \
    dixième, `null` sans tempo), `beats` (chaque temps), `bars` (temps forts, débuts de mesure \
    à quatre temps) en tableaux d'instants du média avec leurs `_display`, et `drops` \
    (montées d'énergie sur un temps fort, `strength` de 0 à 1) ; analysé une fois puis lu du \
    cache, `range` ne choisit que les instants rendus. op silences : les passages où le son \
    reste sous `threshold_db` (−40 dBFS par défaut) au moins `min_duration` (\"1/2\" par \
    défaut), en deux tableaux d'instants du média, `starts` et `ends`, avec leurs `_display` ; \
    `range` rogne à la part qu'un clip joue ; détectés à chaque appel. op words : le début et la \
    fin de chaque mot dit, en colonnes `text`, `starts`, `ends` (et `_display`), `confidence` \
    de 0 à 1 — d'un média (`media_id`, `range`, en temps du média) ou d'une piste (`track` ou \
    `track_id` : ses clips actifs bout à bout, en temps de la piste) ; avec `text` (ou `texts`, \
    un par clip), ce texte est aligné sur la voix et rendu tel quel, mot non reconnu à confiance \
    0 ; sans, la voix est transcrite (whisper.cpp local, `model` base par défaut, téléchargé une \
    fois ; refusé par model_missing hors ligne, par no_transcriber si le serveur ne transcrit \
    pas) ; une minute de voix prend une dizaine de secondes. Refusé si aucun projet n'est \
    ouvert.";

/// Paramètres de `media_analyze` : une op par appel, que `op` discrimine.
// Comme `preview` : `schemars` écrit un `oneOf` sans `type` à la racine,
// que `described_tool` refuse.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(extend("type" = "object"))]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum AnalyzeParams {
    /// Les pics audio d'un média.
    Waveform(WaveformParams),
    /// La sonie d'un média.
    Loudness(LoudnessParams),
    /// Le rythme d'une musique.
    Beats(BeatsParams),
    /// Les silences d'un média (SV-429).
    Silences(SilencesParams),
    /// Le temps de chaque mot dit, d'un média ou d'une piste (SV-451).
    Words(WordsParams),
}

/// Paramètres de l'op `loudness`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct LoudnessParams {
    /// Identifiant du média, forme décimale de son entier : `"12"`.
    media_id: String,
    /// La plage du média à mesurer, en temps du média — celle d'un clip
    /// pour le normaliser ; absente, tout le média.
    #[serde(default)]
    range: Option<RangeParams>,
}

/// Paramètres de l'op `waveform`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct WaveformParams {
    /// Identifiant du média, forme décimale de son entier : `"12"`.
    media_id: String,
    /// La plage du média à lire, en temps du média ; absente, tout le
    /// média.
    #[serde(default)]
    range: Option<RangeParams>,
    /// Nombre de seaux, de 1 à 2000 ; 500 par défaut.
    #[serde(default)]
    #[schemars(range(min = 1, max = MAX_BUCKETS))]
    buckets: Option<u32>,
}

impl SvarogServer {
    /// `media_analyze` : l'op demandée, sur le projet ouvert.
    ///
    /// Asynchrone pour `words`, dont la transcription tourne hors de
    /// l'exécuteur ; les autres ops répondent sur son fil, comme avant.
    pub(super) fn media_analyze(
        &self,
        Parameters(params): Parameters<AnalyzeParams>,
    ) -> Answer<'_> {
        Box::pin(async move {
            match params {
                AnalyzeParams::Waveform(params) => self.waveform(params),
                AnalyzeParams::Loudness(params) => self.loudness(params),
                AnalyzeParams::Beats(params) => self.beats(params),
                AnalyzeParams::Silences(params) => self.silences(params),
                AnalyzeParams::Words(params) => self.words_of(params).await,
            }
        })
    }

    /// L'op `waveform`.
    fn waveform(&self, params: WaveformParams) -> Result<CallToolResult, ToolFailure> {
        let id = ids::read(&params.media_id, "media_id")?;
        let sampling = Sampling {
            range: params.range.map(RangeParams::range).transpose()?,
            buckets: buckets(params.buckets)?,
        };
        let mut service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let peaks = service
            .media_waveform(id, sampling)
            .map_err(ToolError::from)?;
        Ok(structured(json!({
            "media_id": text(id),
            "buckets": peaks.len(),
            "peaks": arrays(&peaks),
        }))?)
    }
}

impl SvarogServer {
    /// L'op `loudness`.
    fn loudness(&self, params: LoudnessParams) -> Result<CallToolResult, ToolFailure> {
        let id = ids::read(&params.media_id, "media_id")?;
        let range = params.range.map(RangeParams::range).transpose()?;
        let service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let loudness = service
            .media()
            .loudness(id, range)
            .map_err(ToolError::from)?;
        Ok(structured(json!({
            "media_id": text(id),
            "integrated_lufs": tenth(loudness.integrated),
            "peak_dbfs": loudness.peak.map(tenth),
        }))?)
    }
}

/// `tenths` dixièmes, en nombre décimal pour la réponse.
fn tenth(tenths: i32) -> Value {
    json!(f64::from(tenths) / 10.0)
}

/// Le nombre de seaux demandé, ou celui par défaut.
fn buckets(asked: Option<u32>) -> Result<NonZeroUsize, ToolError> {
    let asked = asked.unwrap_or(DEFAULT_BUCKETS);
    (asked <= MAX_BUCKETS)
        .then(|| usize::try_from(asked).ok().and_then(NonZeroUsize::new))
        .flatten()
        .ok_or_else(|| {
            tool_error(
                INVALID_LIMIT,
                format!("buckets {asked} : de 1 à {MAX_BUCKETS} seaux"),
            )
            .with_details(json!({ "parameter": "buckets" }))
        })
}

/// Les pics en trois tableaux parallèles, arrondis au millième.
fn arrays(peaks: &[Peak]) -> Value {
    let column = |read: fn(&Peak) -> f32| -> Vec<Value> {
        peaks
            .iter()
            .map(|peak| json!(thousandth(read(peak))))
            .collect()
    };
    json!({
        "min": column(|peak| peak.min),
        "max": column(|peak| peak.max),
        "rms": column(|peak| peak.rms),
    })
}

/// `amplitude` arrondie au millième.
fn thousandth(amplitude: f32) -> f32 {
    (amplitude * 1_000.0).round() / 1_000.0
}
