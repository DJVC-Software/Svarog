//! La source d'un clip posé (`insert`, `overwrite`) : le média, par son
//! identifiant ou son chemin, et la part jouée.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{TimeRange, Timecode};

use crate::error::adapter::{EXCLUSIVE_PARAMS, MISSING_MEDIA};
use crate::error::{ToolError, tool_error};
use crate::tools::paths::ToolPath;
use crate::tools::{ids, time};

use super::Pending;
use super::op::Span;
use super::sound::Sound;

/// La part d'un média qu'un clip joue.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SourceParams {
    /// Média joué, forme décimale de l'identifiant que `media_import` a
    /// rendu. Ou bien `path`.
    #[serde(default)]
    media_id: Option<String>,
    /// Chemin absolu du fichier, sous une racine autorisée, à la place de
    /// `media_id` : il est importé avant l'opération, comme par
    /// `media_import` (même contenu, même identifiant), une fois par
    /// chemin dans un lot. Une suite d'images par son motif
    /// (`…/frames/%05d.png`) ou son dossier, à la cadence de la timeline.
    #[serde(default)]
    path: Option<ToolPath>,
    /// Premier instant joué dans le média, inclus ; zéro par défaut.
    #[serde(default)]
    start: Option<String>,
    /// Longueur jouée, strictement positive ; par défaut, tout le média
    /// depuis `start`, arrondi à la trame d'en dessous. La fin, exclue,
    /// est `start + duration`, et ne peut pas dépasser la durée du média.
    #[serde(default)]
    duration: Option<String>,
}

impl SourceParams {
    /// Le chemin à importer, s'il n'y a que lui : un `media_id` écrit à
    /// côté se refuse à la lecture, pas à l'import.
    pub(in crate::tools::timeline::edit) fn path_to_import(&self) -> Option<&ToolPath> {
        self.path.as_ref().filter(|_| self.media_id.is_none())
    }

    /// Le chemin remplacé par le média que son import a rendu.
    pub(in crate::tools::timeline::edit) fn imported(&mut self, media_id: String) {
        self.path = None;
        self.media_id = Some(media_id);
    }

    /// Le clip à créer, posé en `at`.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `media_id` n'est pas une forme décimale ;
    /// `exclusive_params` avec `media_id` et `path` ensemble ;
    /// `missing_media` sans l'un ni l'autre, ou avec un `path` que rien
    /// n'a importé ; `invalid_time` si une borne n'est écrite dans aucune
    /// des formes admises ; `empty_range` ou `overflow` si le domaine
    /// refuse l'intervalle. Que le média existe et que la part tienne
    /// dedans, c'est le domaine qui le dira, à l'opération.
    pub(super) fn pending(self, at: Timecode, sound: Sound) -> Result<Pending, ToolError> {
        let media = match (self.media_id, self.path) {
            (Some(id), None) => ids::read(&id, "source.media_id")?,
            (Some(_), Some(_)) => {
                return Err(refused(
                    EXCLUSIVE_PARAMS,
                    "source.path",
                    "source.media_id et source.path désignent le même média : l'un ou l'autre",
                ));
            }
            (None, _) => {
                return Err(refused(
                    MISSING_MEDIA,
                    "source.media_id",
                    "média manquant : source.media_id ou source.path",
                ));
            }
        };
        let start = self
            .start
            .as_deref()
            .map(|text| time::read(text, "source.start"))
            .transpose()?;
        let duration = self
            .duration
            .as_deref()
            .map(|text| time::read(text, "source.duration"))
            .transpose()?;
        let source = match duration {
            Some(duration) => {
                Span::Written(TimeRange::new(start.unwrap_or(Timecode::ZERO), duration)?)
            }
            None => Span::Rest(start),
        };
        Ok(Pending {
            media,
            source,
            at,
            sound,
        })
    }
}

/// La part d'un arrêt sur image tenu `hold`, depuis le début de `span`.
///
/// # Errors
///
/// `exclusive_params` si `span` écrit une durée.
pub(super) fn frozen(span: Span, hold: Timecode) -> Result<Span, ToolError> {
    match span {
        Span::Rest(start) => Ok(Span::Frozen(start.unwrap_or(Timecode::ZERO), hold)),
        Span::Written(_) | Span::Frozen(..) => Err(refused(
            EXCLUSIVE_PARAMS,
            "freeze",
            "freeze tient une seule trame : source.duration ne s'écrit pas avec lui",
        )),
    }
}

/// Le refus `code` de la forme d'une source, qui nomme `parameter`.
fn refused(code: &'static str, parameter: &str, message: &str) -> ToolError {
    tool_error(code, message).with_details(json!({ "parameter": parameter }))
}
