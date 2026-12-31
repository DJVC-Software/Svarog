//! La réponse du contrôle : les alertes sous leur code publié, ce que la
//! mesure du son a lu, les conseils du réseau visé, et ce que `fix` a
//! posé.

use serde_json::{Map, Value, json};
use svarog_timeline::{Alert, Defect, MixLevels, Network, Tip};

use super::super::render;
use super::{MOST, advice};
use crate::error::{ToolError, text};
use crate::tools::time;

/// `fixed`, `forecast` et `warnings` ajoutés à la réponse `answered`,
/// s'il y en a.
pub(super) fn added(
    answered: &mut Value,
    fixed: Option<usize>,
    forecast: Option<Value>,
    warnings: Option<Vec<Value>>,
) {
    if let Some(fields) = answered.as_object_mut() {
        if let Some(fixed) = fixed {
            fields.insert("fixed".to_owned(), json!(fixed));
        }
        if let Some(forecast) = forecast {
            fields.insert("forecast".to_owned(), forecast);
        }
        if let Some(warnings) = warnings {
            fields.insert("warnings".to_owned(), Value::Array(warnings));
        }
    }
}

/// La réponse : les alertes, leur nombre, ce que la mesure a lu, et les
/// conseils pour le réseau visé.
pub(super) fn answer(
    alerts: &[Alert],
    levels: Option<&MixLevels>,
    advised: Option<&(Network, Vec<Tip>)>,
) -> Result<Value, ToolError> {
    let mut fields = Map::new();
    fields.insert("count".to_owned(), json!(alerts.len()));
    let listed = alerts.iter().take(MOST).map(alert).collect();
    fields.insert("alerts".to_owned(), Value::Array(listed));
    let integrated = levels.map(|levels| tenths(levels.integrated));
    fields.insert("integrated_lufs".to_owned(), json!(integrated));
    let peak = levels.and_then(MixLevels::true_peak).map(tenths);
    fields.insert("true_peak_dbtp".to_owned(), json!(peak));
    if let Some((network, tips)) = advised {
        fields.insert("network".to_owned(), json!(network.preset()));
        let listed = tips.iter().map(advice::tip).collect();
        fields.insert("advice".to_owned(), Value::Array(listed));
    }
    render::measured(fields)
}

/// Une alerte : son code, son début et sa fin, ce qu'elle nomme, et la
/// valeur de son code.
fn alert(alert: &Alert) -> Value {
    let mut fields = Map::new();
    let (code, value) = code(alert.defect);
    fields.insert("code".to_owned(), json!(code));
    fields.insert("start".to_owned(), time::compact(alert.range.start()));
    fields.insert("end".to_owned(), time::compact(alert.range.end()));
    if !alert.tracks.is_empty() {
        let ids = alert.tracks.iter().map(|id| text(*id)).collect();
        fields.insert("track_ids".to_owned(), Value::Array(ids));
    }
    if !alert.clips.is_empty() {
        let ids = alert.clips.iter().map(|id| text(*id)).collect();
        fields.insert("clip_ids".to_owned(), Value::Array(ids));
    }
    if let Some((name, value)) = value {
        fields.insert(name.to_owned(), value);
    }
    Value::Object(fields)
}

/// Le code publié d'un défaut, et le champ de sa valeur s'il en a une.
fn code(defect: Defect) -> (&'static str, Option<(&'static str, Value)>) {
    match defect {
        Defect::VoiceOverlap => ("voice_overlap", None),
        Defect::DialogueGap => ("dialogue_gap", None),
        Defect::MusicNotDucked { drop } => ("music_not_ducked", Some(("drop_db", json!(drop)))),
        Defect::EffectOffMarker { offset } => {
            ("effect_off_marker", Some(("offset", time::compact(offset))))
        }
        Defect::Loudness { measured } => ("loudness", Some(("lufs", tenths(measured)))),
        Defect::TruePeak { measured } => ("true_peak", Some(("dbtp", tenths(measured)))),
        Defect::TextOverSubject { layer } => ("text_over_subject", Some(("layer_id", text(layer)))),
        Defect::SubtitlesOverSubject => ("subtitles_over_subject", None),
    }
}

/// `tenths` dixièmes, en nombre décimal.
fn tenths(tenths: i32) -> Value {
    json!(f64::from(tenths) / 10.0)
}
