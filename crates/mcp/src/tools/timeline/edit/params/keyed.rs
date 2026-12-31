//! Un membre de `transform` (SV-422) ou de `effects` (SV-446) fixe ou
//! animé : un entier, ou
//! `{"keys": [{"at", "value", "ease"}]}`.
//!
//! **La même forme qu'au fichier**, pour que l'agent recopie dans un
//! paramètre ce que `timeline_inspect` lui a rendu (le `at_display` de la
//! réponse en moins). Un entier remplace les images clés du membre : la
//! valeur redevient fixe. Des images clés remplacent toutes celles du
//! membre : l'appel dit la courbe entière, comme il dit la transformation
//! entière, et `timeline_undo` la défait d'un pas.
//!
//! `at` se compte depuis le début du clip sur la piste, dans les deux
//! écritures du temps (ADR 0007) ; `ease` vaut `linear` par défaut, ou
//! `ease` pour adoucir l'entrée et la sortie du segment qui suit. Une
//! liste vide, ou deux images clés au même instant, sont refusées en
//! `invalid_params` ; une valeur hors bornes aussi, le membre nommé.

use std::borrow::Cow;

use rmcp::schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::Deserialize;
use serde_json::json;
use svarog_timeline::{Animated, Ease, Keyframe, Keys, Level};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::time;

/// Un membre tel que l'appel l'écrit.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(in crate::tools::timeline::edit) enum MemberParam {
    /// La même valeur pendant tout le clip.
    Fixed(i32),
    /// Des images clés.
    Keyed {
        /// Les images clés, rangées par instant.
        keys: Vec<KeyParam>,
    },
}

/// Une image clé telle que l'appel l'écrit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct KeyParam {
    at: String,
    value: i32,
    #[serde(default)]
    ease: Ease,
}

/// Le schéma d'un membre de bornes `MIN` à `MAX` : celles que le
/// domaine tient, publiées pour que l'agent ne les devine pas.
pub(in crate::tools::timeline::edit) struct Member<const MIN: i32, const MAX: i32>;

impl<const MIN: i32, const MAX: i32> JsonSchema for Member<MIN, MAX> {
    fn schema_name() -> Cow<'static, str> {
        format!("Member_{MIN}_{MAX}").replace('-', "m").into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let value = json!({ "type": "integer", "minimum": MIN, "maximum": MAX });
        json_schema!({
            "anyOf": [
                value,
                {
                    "type": "object",
                    "properties": { "keys": {
                        "description": "Images clés, au moins une, rangées par instant, \
                            deux jamais au même : la valeur s'interpole entre deux, \
                            reste la leur avant la première et après la dernière.",
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "at": {
                                    "description": "Instant depuis le début du clip sur la \
                                        piste, en num/den ou HH:MM:SS.mmm.",
                                    "type": "string"
                                },
                                "value": {
                                    "description": "La valeur à cet instant.",
                                    "type": "integer", "minimum": MIN, "maximum": MAX
                                },
                                "ease": {
                                    "description": "Vers l'image clé suivante : linear \
                                        (défaut) à vitesse constante, ease adoucie à \
                                        l'entrée et à la sortie.",
                                    "type": "string", "enum": ["linear", "ease"]
                                }
                            },
                            "required": ["at", "value"],
                            "additionalProperties": false
                        }
                    } },
                    "required": ["keys"],
                    "additionalProperties": false
                }
            ]
        })
    }
}

/// `given`, le membre `name` de l'objet `object` (`transform`,
/// `effects` depuis SV-446, `mask` depuis SV-447), borné et jugé s'il est nommé.
///
/// # Errors
///
/// `invalid_params` pour une valeur hors bornes ou une liste d'images
/// clés vide ou hors d'ordre ; `invalid_time` pour un instant mal écrit.
pub(in crate::tools::timeline::edit) fn animated<const MIN: i32, const MAX: i32>(
    given: Option<MemberParam>,
    object: &'static str,
    name: &str,
) -> Result<Option<Animated<MIN, MAX>>, ToolError> {
    let refused = |message: String| {
        tool_error(INVALID_PARAMS, format!("{object}.{name} : {message}"))
            .with_details(json!({ "parameter": format!("{object}.{name}") }))
    };
    let at = match object {
        "effects" => "effects.keys.at",
        "mask" => "mask.keys.at",
        _ => "transform.keys.at",
    };
    let Some(given) = given else {
        return Ok(None);
    };
    let keys = match given {
        MemberParam::Fixed(value) => {
            let level = Level::new(value).map_err(|error| refused(error.to_string()))?;
            return Ok(Some(Animated::Fixed(level)));
        }
        MemberParam::Keyed { keys } => keys,
    };
    let mut read = Vec::with_capacity(keys.len());
    for key in keys {
        read.push(Keyframe {
            at: time::read(&key.at, at)?,
            value: Level::new(key.value).map_err(|error| refused(error.to_string()))?,
            ease: key.ease,
        });
    }
    let keys = Keys::new(read).map_err(|error| refused(error.to_string()))?;
    Ok(Some(Animated::Keyed { keys }))
}
