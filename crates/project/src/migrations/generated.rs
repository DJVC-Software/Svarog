//! Du schéma 2 au schéma 3 : la table des médias générés (SV-512,
//! ADR 0021), vide, dans l'index des médias.
//!
//! Un fichier d'avant ne portait aucun média généré : la table qu'on lui
//! pose est donc vide. L'index la lit absente comme vide, parce qu'il
//! s'écrit aussi hors du fichier de projet (`media/src/index.rs`) ; la
//! poser ici garde la chaîne contiguë (`migrations/tests.rs`) et dit, dans
//! la valeur migrée, la forme du schéma 3. La version monte surtout pour
//! qu'un Svarog du schéma 2 refuse en clair un fichier qui porte une
//! recette, plutôt que de buter sur une clé qu'il ne connaît pas.

use serde::de::Error as _;
use serde_json::{Map, Value};

use crate::error::Error;
use crate::migrations::Migration;

/// La clé que l'étape pose dans l'index des médias.
const GENERATED: &str = "generated";

/// Pose `"generated": {}` dans `media` d'un projet au schéma 2.
pub(super) struct AddGenerated;

impl Migration for AddGenerated {
    fn from(&self) -> u32 {
        2
    }

    fn to(&self) -> u32 {
        3
    }

    fn apply(&self, mut value: Value) -> Result<Value, Error> {
        let media = value
            .get_mut("media")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| Error::Migration {
                from: self.from(),
                to: self.to(),
                source: serde_json::Error::custom("l'index des médias n'est pas un objet"),
            })?;
        media
            .entry(GENERATED)
            .or_insert_with(|| Value::Object(Map::new()));
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_schema_2_project_gains_an_empty_table_of_generated_media() -> Result<(), Error> {
        let migrated =
            AddGenerated.apply(json!({"schema_version": 2, "media": {"entries": {}}}))?;
        assert_eq!(
            migrated,
            json!({"schema_version": 2, "media": {"entries": {}, "generated": {}}})
        );
        Ok(())
    }

    #[test]
    fn a_project_without_a_media_index_is_named_by_the_step() {
        let error = AddGenerated.apply(json!({"schema_version": 2})).err();
        assert_eq!(
            error.map(|error| error.to_string()),
            Some(
                "projet au schéma 2, migration vers le schéma 3 : l'index des médias n'est pas un objet"
                    .to_owned()
            )
        );
    }
}
