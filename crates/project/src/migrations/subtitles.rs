//! Du schéma 1 au schéma 2 : l'index des pistes de sous-titres, vide.
//!
//! Le schéma 1 n'a pas de clé `subtitles` ; le schéma 2 l'exige, comme il
//! exige `metadata`, `timeline`, `media`, `glossary` et `settings` — un
//! champ du projet n'est pas facultatif parce qu'il est arrivé en dernier.
//! Un fichier d'avant n'attachait aucun sous-titre : la carte qu'on lui
//! pose est donc vide, et c'est la seule lecture possible de ce qu'il
//! disait.
//!
//! **La clé est écrite même si `serde` saurait la défaut-er.** La chaîne
//! des migrations va du premier schéma au courant sans trou
//! (`migrations/tests.rs`, `covers`) : une montée de `CURRENT_SCHEMA` sans
//! son étape ne compile pas le silence, elle fait échouer ce test-là. Et
//! une clé posée ici est une clé que le typage exige, donc un fichier v1
//! sans elle est refusé si l'étape disparaît.

use serde::de::Error as _;
use serde_json::{Map, Value};

use crate::error::Error;
use crate::migrations::Migration;

/// La clé que l'étape pose à la racine.
const SUBTITLES: &str = "subtitles";

/// Pose `"subtitles": {}` à la racine d'un projet au schéma 1.
pub(super) struct AddSubtitles;

impl Migration for AddSubtitles {
    fn from(&self) -> u32 {
        1
    }

    fn to(&self) -> u32 {
        2
    }

    fn apply(&self, mut value: Value) -> Result<Value, Error> {
        let root = value.as_object_mut().ok_or_else(|| Error::Migration {
            from: self.from(),
            to: self.to(),
            source: serde_json::Error::custom("la racine n'est pas un objet"),
        })?;
        root.insert(SUBTITLES.to_owned(), Value::Object(Map::new()));
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_schema_1_project_gains_an_empty_subtitle_index() -> Result<(), Error> {
        let migrated = AddSubtitles.apply(json!({"schema_version": 1, "metadata": {}}))?;
        assert_eq!(
            migrated,
            json!({"schema_version": 1, "metadata": {}, "subtitles": {}}),
            "la version est réécrite par la chaîne, pas par l'étape"
        );
        Ok(())
    }

    /// Une valeur qui n'est pas un objet n'a pas de racine où poser la
    /// clé : l'étape le dit, plutôt que de rendre la valeur telle quelle
    /// et de laisser le typage nommer la clé manquante.
    #[test]
    fn a_root_that_is_not_an_object_is_named_by_the_step() {
        let error = AddSubtitles.apply(json!([1])).err();
        assert_eq!(
            error.map(|error| error.to_string()),
            Some(
                "projet au schéma 1, migration vers le schéma 2 : la racine n'est pas un objet"
                    .to_owned()
            )
        );
    }
}
