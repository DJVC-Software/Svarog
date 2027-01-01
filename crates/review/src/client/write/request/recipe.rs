//! La recette d'un média généré (SV-513) : `media_import` avec `recipe`,
//! pour la poser, la régler ou arrêter sa génération. Aucune pose sur une
//! piste : le média entre dans la liste des médias, d'où il se glisse.

use rmcp::model::{CallToolRequestParams, JsonObject};
use serde_json::{Map, Value, json};

use crate::domain::Tune;

/// `media_import {recipe}` de `tune`.
pub(super) fn recipe(tune: &Tune) -> CallToolRequestParams {
    let recipe = match tune {
        Tune::Pose {
            extension,
            generator,
        } => json!({ "extension": extension, "generator": generator }),
        Tune::Retune {
            media,
            values,
            duration,
        } => {
            let mut asked = Map::new();
            asked.insert("media_id".to_owned(), json!(media));
            if !values.is_empty() {
                asked.insert("values".to_owned(), json!(values));
            }
            if let Some(duration) = duration {
                asked.insert("duration".to_owned(), json!(duration));
            }
            Value::Object(asked)
        }
        Tune::Cancel { media } => json!({ "media_id": media, "cancel": true }),
    };
    let mut arguments = JsonObject::new();
    arguments.insert("recipe".to_owned(), recipe);
    CallToolRequestParams::new("media_import").with_arguments(arguments)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn a_retuned_value_is_sent_under_its_name_without_duration() {
        let tune = Tune::Retune {
            media: "4".into(),
            values: BTreeMap::from([("title".to_owned(), json!("Loyers"))]),
            duration: None,
        };
        let call = recipe(&tune);
        assert_eq!(call.name, "media_import");
        let sent = json!({ "recipe": { "media_id": "4", "values": { "title": "Loyers" } } });
        assert_eq!(call.arguments, sent.as_object().cloned());
    }

    #[test]
    fn a_cancel_names_only_the_media() {
        let call = recipe(&Tune::Cancel { media: "4".into() });
        let sent = json!({ "recipe": { "media_id": "4", "cancel": true } });
        assert_eq!(call.arguments, sent.as_object().cloned());
    }
}
