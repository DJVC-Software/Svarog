//! `media_analyze`, op `silences` (SV-429) : les passages où le son d'un
//! média reste sous un niveau assez longtemps, ce que « Couper les
//! silences » de la fenêtre propose de retirer.
//!
//! **Le détecteur de SV-305 sert tel quel** (`FfmpegSilenceDetector`,
//! `silencedetect` de ffmpeg) : cette op ne fait que le brancher au projet
//! ouvert, sans cache, comme la sonie — le seuil change d'un appel à
//! l'autre.
//!
//! **Des tableaux parallèles, pas des objets**, comme les temps de
//! `beats` : `starts` et `ends`, chacun doublé de son `_display`
//! (ADR 0007). Une prise de dix minutes coupée toutes les deux secondes
//! pèse ainsi 20 Kio, sous les 64 Kio d'une réponse. `range` ne garde que
//! ce qui le recoupe, rogné à ses bornes : la part d'un média qu'un clip
//! joue.

use rmcp::model::CallToolResult;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_media::SilenceThreshold;
use svarog_timeline::{TimeRange, Timecode};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::server::SvarogServer;
use crate::tools::timeline::RangeParams;
use crate::tools::{ids, time};

use super::beats::column;
use super::structured;

/// La durée minimale d'un silence quand l'appel n'en donne pas : la
/// respiration d'un locuteur entre deux phrases.
const DEFAULT_MIN_DURATION: (i64, u32) = (1, 2);

/// Paramètres de l'op `silences`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SilencesParams {
    /// Identifiant du média, forme décimale de son entier : `"12"`.
    media_id: String,
    /// La part du média à rendre, en temps du média — celle d'un clip ;
    /// absente, tout le média. Un silence qui la déborde est rogné à ses
    /// bornes.
    #[serde(default)]
    range: Option<RangeParams>,
    /// Le niveau sous lequel le son est un silence, en dBFS, au plus 0 ;
    /// −40 par défaut, le souffle d'un micro.
    #[serde(default)]
    #[schemars(range(max = 0))]
    threshold_db: Option<i16>,
    /// La durée en dessous de laquelle un creux n'est pas un silence, en
    /// `"num/den"` ou en secondes `"0.5"` ; `"1/2"` par défaut.
    #[serde(default)]
    min_duration: Option<String>,
}

impl SvarogServer {
    /// L'op `silences`.
    pub(super) fn silences(&self, params: SilencesParams) -> Result<CallToolResult, ToolFailure> {
        let id = ids::read(&params.media_id, "media_id")?;
        let range = params.range.map(RangeParams::range).transpose()?;
        let threshold = threshold(params.threshold_db, params.min_duration.as_deref())?;
        let service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let found = service
            .media()
            .silences(id, threshold)
            .map_err(ToolError::from)?;
        let kept = found
            .into_iter()
            .filter_map(|silence| clipped(silence, range));
        let (starts, ends): (Vec<Timecode>, Vec<Timecode>) =
            kept.map(|silence| (silence.start(), silence.end())).unzip();
        let mut answer = Map::new();
        answer.insert("media_id".to_owned(), json!(text(id)));
        column(&mut answer, "starts", starts.iter());
        column(&mut answer, "ends", ends.iter());
        Ok(structured(Value::Object(answer))?)
    }
}

/// Le seuil que l'appel donne, ou celui par défaut.
fn threshold(db: Option<i16>, min_duration: Option<&str>) -> Result<SilenceThreshold, ToolError> {
    let min_duration = match min_duration {
        Some(written) => time::read(written, "min_duration")?,
        None => Timecode::new(DEFAULT_MIN_DURATION.0, DEFAULT_MIN_DURATION.1)
            .map_err(ToolError::from)?,
    };
    let db = db.unwrap_or(SilenceThreshold::DEFAULT_DB);
    SilenceThreshold::new(db, min_duration).map_err(|refused| {
        let parameter = if db > 0 {
            "threshold_db"
        } else {
            "min_duration"
        };
        tool_error(INVALID_PARAMS, refused.to_string())
            .with_details(json!({ "parameter": parameter }))
    })
}

/// `silence` rogné à `range` ; `None` s'il ne le recoupe pas.
fn clipped(silence: TimeRange, range: Option<TimeRange>) -> Option<TimeRange> {
    let Some(range) = range else {
        return Some(silence);
    };
    let start = silence.start().max(range.start());
    let end = silence.end().min(range.end());
    TimeRange::new(start, end.checked_sub(start).ok()?).ok()
}
