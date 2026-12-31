//! `media_analyze`, op `beats` (SV-432) : le rythme d'une musique — tempo,
//! temps, temps forts, drops — pour caler coupes, coups de zoom et
//! pulsations sans l'écouter.
//!
//! **Analysé une fois, relu du cache** (`MediaService::beats`), sur tout le
//! média ; `range` ne fait que choisir les instants rendus.
//!
//! **Des tableaux parallèles, pas des objets**, comme les pics : trois
//! minutes à 120 BPM font 360 temps, et une clé par temps doublerait la
//! réponse. Chaque instant s'écrit deux fois (ADR 0007) : `beats` en
//! `"num/den"`, à recopier dans un paramètre, et `beats_display` à lire.
//! Une musique trop longue pour 64 Kio se lit par plages.

use rmcp::model::CallToolResult;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_media::Beats;
use svarog_timeline::{TimeRange, Timecode};

use crate::error::{ToolError, ToolFailure, text};
use crate::server::SvarogServer;
use crate::tools::timeline::RangeParams;
use crate::tools::{ids, time};

use super::structured;

/// Paramètres de l'op `beats`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct BeatsParams {
    /// Identifiant du média, forme décimale de son entier : `"12"`.
    media_id: String,
    /// Les instants à rendre, en temps du média ; absente, tout le média.
    /// L'analyse porte toujours sur tout le média.
    #[serde(default)]
    range: Option<RangeParams>,
}

impl SvarogServer {
    /// L'op `beats`.
    pub(super) fn beats(&self, params: BeatsParams) -> Result<CallToolResult, ToolFailure> {
        let id = ids::read(&params.media_id, "media_id")?;
        let range = params.range.map(RangeParams::range).transpose()?;
        let mut service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let beats = service.media_beats(id).map_err(ToolError::from)?;
        let mut answer = Map::new();
        answer.insert("media_id".to_owned(), json!(text(id)));
        answer.insert("bpm".to_owned(), bpm(&beats));
        let inside = |at: &Timecode| range.is_none_or(|range: TimeRange| range.contains(*at));
        column(
            &mut answer,
            "beats",
            beats.beats.iter().filter(|at| inside(at)),
        );
        column(
            &mut answer,
            "bars",
            beats.bars.iter().filter(|at| inside(at)),
        );
        let drops: Vec<Value> = beats
            .surges
            .iter()
            .filter(|surge| inside(&surge.at))
            .map(|surge| {
                let mut drop = Map::new();
                time::write(&mut drop, "at", surge.at);
                drop.insert("strength".to_owned(), thousandths(surge.strength));
                Value::Object(drop)
            })
            .collect();
        answer.insert("drops".to_owned(), Value::Array(drops));
        Ok(structured(Value::Object(answer))?)
    }
}

/// Le tempo au dixième de BPM, `null` sans tempo.
#[expect(clippy::cast_precision_loss, reason = "une valeur affichée")]
fn bpm(beats: &Beats) -> Value {
    beats.period.map_or(Value::Null, |period| {
        let tenths = (600.0 * f64::from(period.den().get()) / period.num() as f64).round();
        json!(tenths / 10.0)
    })
}

/// `instants` en deux tableaux parallèles, `name` et `name_display`.
pub(in crate::tools) fn column<'a>(
    answer: &mut Map<String, Value>,
    name: &str,
    instants: impl Iterator<Item = &'a Timecode>,
) {
    let (mut rational, mut display) = (Vec::new(), Vec::new());
    for at in instants {
        let mut fields = Map::new();
        time::write(&mut fields, "at", *at);
        rational.push(fields.remove("at").unwrap_or(Value::Null));
        display.push(fields.remove("at_display").unwrap_or(Value::Null));
    }
    answer.insert(name.to_owned(), Value::Array(rational));
    answer.insert(format!("{name}_display"), Value::Array(display));
}

/// Des millièmes en nombre décimal.
fn thousandths(value: u16) -> Value {
    json!(f64::from(value) / 1_000.0)
}
