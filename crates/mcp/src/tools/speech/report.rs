//! Ce que les deux outils rendent : la phrase importée, et le catalogue.
//!
//! **Une durée s'écrit deux fois** (ADR 0007) : `duration` en `"num/den"`,
//! que l'agent recopie dans `timeline_edit insert`, et `duration_display`
//! en `HH:MM:SS.mmm`. C'est la durée que la sonde a lue à l'import, celle
//! qui borne un clip — pas celle que le moteur annonce, qu'une phrase
//! reprise n'a pas. Elle n'est pas ramenée à la trame du projet : une
//! voix qui tombe entre deux trames se pose raccourcie à la précédente,
//! que le refus `off_frame` de la timeline nomme (SV-266).
//!
//! **Un chemin rendu est relatif à sa racine**, `/` pour séparateur, comme
//! le projet écrit les siens (ADR 0005) : ni la racine ni la forme
//! canonique ne sortent. C'est le premier outil à rendre un chemin : les
//! autres ne rendent qu'un `file_name` (`media/report.rs`,
//! `render/report.rs`), et SV-262 porte leur alignement. L'agent lit donc
//! deux formes selon l'outil — écart consigné dans SV-148, que la décision
//! du ticket (un `path` recopiable) a préféré à un nom de fichier seul.
//!
//! **Une énumération s'écrit en `snake_case`** : l'unité d'un coût, le genre
//! d'une voix, le moteur — par le même nom que les refus publient.
//!
//! **Le catalogue est pesé** : une liste au-delà des 64 Kio d'une réponse
//! est un refus, jamais une troncature. Quatrième écriture de ce plafond
//! dans le crate (`tools/media.rs`, `tools/render.rs`,
//! `tools/timeline/render.rs`) : les réunir touche trois domaines livrés,
//! hors du périmètre de ce ticket.

use std::path::{Component, Path};

use serde_json::{Map, Value, json};
use svarog_media::ImportReport;
use svarog_speech::{Cost, CostUnit, Gender, Provider, Voice};

use crate::error::adapter::RESPONSE_TOO_LARGE;
use crate::error::speech::provider_name;
use crate::error::{ToolError, text, tool_error};
use crate::tools::time;

use super::engine::Said;

/// Ce que l'objet d'une réponse pèse au plus (ADR 0007) : 64 Kio d'UTF-8.
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

/// La réponse de `speech_synthesize`.
///
/// `path` est le fichier rangé, déjà écrit depuis la racine qui le
/// contient.
pub(super) fn synthesized(report: &ImportReport, said: &Said, path: &Path) -> Value {
    let mut fields = Map::new();
    fields.insert("media_id".to_owned(), text(report.id));
    time::write(&mut fields, "duration", report.info.duration);
    fields.insert("cost".to_owned(), said.cost.map_or(Value::Null, cost));
    fields.insert("reused".to_owned(), json!(said.reused));
    fields.insert("path".to_owned(), written(path));
    Value::Object(fields)
}

/// La réponse de `speech_voices`, pesée.
///
/// # Errors
///
/// `response_too_large` si la liste dépasse les 64 Kio d'une réponse.
pub(super) fn voices(provider: &Provider, voices: &[Voice]) -> Result<Value, ToolError> {
    let listed: Vec<Value> = voices.iter().map(voice).collect();
    let response = json!({ "provider": provider_name(provider), "voices": listed });
    let bytes = response.to_string().len();
    if bytes > MAX_RESPONSE_BYTES {
        return Err(tool_error(
            RESPONSE_TOO_LARGE,
            format!("réponse de {bytes} octets, au plus {MAX_RESPONSE_BYTES}"),
        )
        .with_details(json!({ "bytes": bytes, "maximum": MAX_RESPONSE_BYTES })));
    }
    Ok(response)
}

/// Une voix : de quoi la choisir et la demander. Le moteur qui la sert est
/// dit une fois, en tête : c'est celui du serveur pour toutes.
fn voice(voice: &Voice) -> Value {
    json!({
        "id": voice.id.as_str(),
        "name": voice.name,
        "language": voice.language.as_str(),
        "gender": voice.gender.map(gender),
    })
}

const fn gender(gender: Gender) -> &'static str {
    match gender {
        Gender::Female => "female",
        Gender::Male => "male",
        Gender::Neutral => "neutral",
    }
}

fn cost(cost: Cost) -> Value {
    let unit = match cost.unit {
        CostUnit::Characters => "characters",
        CostUnit::Seconds => "seconds",
    };
    json!({ "units": cost.units, "unit": unit })
}

/// Un chemin relatif, ses composants joints par `/` quel que soit l'OS.
fn written(path: &Path) -> Value {
    let parts: Vec<String> = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    json!(parts.join("/"))
}
