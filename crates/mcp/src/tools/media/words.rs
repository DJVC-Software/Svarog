//! `media_analyze`, op `words` (SV-451) : le temps de chaque mot dit, d'un
//! média ou d'une piste, par le chemin commun de `tools/words.rs`.
//!
//! Un média se désigne par `media_id`, une piste par `track` ou
//! `track_id` ; l'un des deux exactement. La réponse est en colonnes
//! (`words/report.rs`) : une minute de voix, 150 mots, pèse une dizaine de
//! Kio.

use rmcp::model::CallToolResult;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::error::adapter::EXCLUSIVE_PARAMS;
use crate::error::{ToolFailure, text, tool_error};
use crate::server::SvarogServer;
use crate::tools::timeline::RangeParams;
use crate::tools::tracks::{TRACK, TrackRef};
use crate::tools::words::{self, ModelParam, Scope, WordsRequest};
use crate::tools::{ids, language};

use super::structured;

/// Paramètres de l'op `words`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct WordsParams {
    /// Le média, forme décimale de son entier : `"12"`. Ou bien une piste.
    #[serde(default)]
    media_id: Option<String>,
    /// La piste, par son nom exact (`"Voix"`) : ses clips actifs bout à
    /// bout, les mots au temps de la piste.
    #[serde(default)]
    track: Option<String>,
    /// La piste, par son identifiant, à la place de `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Sous `media_id`, la part du média à transcrire, en temps du média ;
    /// absente, tout le média.
    #[serde(default)]
    range: Option<RangeParams>,
    /// Le texte dit, s'il est connu : il est aligné sur la voix et c'est
    /// lui que les mots rendent. Absent, la voix est transcrite.
    #[serde(default)]
    text: Option<String>,
    /// Un texte par clip de la piste, dans leur ordre, à la place de
    /// `text`.
    #[serde(default)]
    texts: Option<Vec<String>>,
    /// Étiquette BCP 47 de la langue dite (`"fr"`) ; absente, détectée.
    #[serde(default)]
    language: Option<String>,
    /// Le modèle whisper ; `base` par défaut. Téléchargé une fois.
    #[serde(default)]
    model: Option<ModelParam>,
}

impl SvarogServer {
    /// L'op `words`.
    pub(super) async fn words_of(
        &self,
        mut params: WordsParams,
    ) -> Result<CallToolResult, ToolFailure> {
        let (scope, named) = scope(&mut params)?;
        let request = WordsRequest {
            scope,
            texts: words::texts(params.text, params.texts)?,
            language: params
                .language
                .as_deref()
                .map(|tag| language::read(tag, "language"))
                .transpose()?,
            model: params.model.unwrap_or_default().into(),
        };
        let found = self.words(request).await?;
        let mut answer = Map::new();
        answer.insert(named.0.to_owned(), named.1);
        words::columns(&mut answer, &found);
        Ok(structured(Value::Object(answer))?)
    }
}

/// Ce que l'appel désigne, et comment la réponse le nomme.
fn scope(params: &mut WordsParams) -> Result<(Scope, (&'static str, Value)), ToolFailure> {
    let track = params.track.is_some() || params.track_id.is_some();
    match (&params.media_id, track) {
        (Some(id), false) => {
            let id = ids::read(id, "media_id")?;
            let range = params.range.take().map(RangeParams::range).transpose()?;
            Ok((Scope::Media { id, range }, ("media_id", text(id))))
        }
        (None, _) if params.range.is_some() => Err(tool_error(
            EXCLUSIVE_PARAMS,
            "range : la part d'un média, sous media_id ; une piste se lit entière",
        )
        .with_details(json!({ "parameter": "range" }))
        .into()),
        (None, _) => {
            let track = TrackRef::read(params.track_id.as_deref(), params.track.take(), TRACK)?;
            let named = match &track {
                TrackRef::Id(id) => ("track_id", text(*id)),
                TrackRef::Name(name) => ("track", json!(name)),
            };
            Ok((Scope::Track(track), named))
        }
        (Some(_), true) => Err(tool_error(
            EXCLUSIVE_PARAMS,
            "media_id et track : un média ou une piste, pas les deux",
        )
        .with_details(json!({ "parameter": "media_id" }))
        .into()),
    }
}
