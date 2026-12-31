//! Ce que les deux outils qui rendent des mots lisent de même : le modèle
//! whisper, et le texte attendu, entier ou par clip.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_speech::ModelSize;

use crate::error::adapter::EXCLUSIVE_PARAMS;
use crate::error::{ToolError, tool_error};

use super::Texts;

/// Le modèle whisper, du plus rapide au plus juste.
#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools) enum ModelParam {
    /// 75 Mo.
    Tiny,
    /// 142 Mo : le défaut, une minute de voix en une dizaine de secondes.
    #[default]
    Base,
    /// 466 Mo.
    Small,
    /// 1,5 Go.
    Medium,
    /// 2,9 Go.
    Large,
}

impl From<ModelParam> for ModelSize {
    fn from(model: ModelParam) -> Self {
        match model {
            ModelParam::Tiny => Self::Tiny,
            ModelParam::Base => Self::Base,
            ModelParam::Small => Self::Small,
            ModelParam::Medium => Self::Medium,
            ModelParam::Large => Self::Large,
        }
    }
}

/// Le texte attendu : `text` pour tout, `texts` un par clip, ou aucun.
///
/// # Errors
///
/// `exclusive_params` si les deux sont donnés.
pub(in crate::tools) fn texts(
    text: Option<String>,
    texts: Option<Vec<String>>,
) -> Result<Texts, ToolError> {
    match (text, texts) {
        (None, None) => Ok(Texts::Heard),
        (Some(text), None) => Ok(Texts::Whole(text)),
        (None, Some(texts)) => Ok(Texts::PerClip(texts)),
        (Some(_), Some(_)) => Err(tool_error(
            EXCLUSIVE_PARAMS,
            "text et texts : un texte pour tout, ou un par clip, pas les deux",
        )
        .with_details(json!({ "parameter": "texts" }))),
    }
}
