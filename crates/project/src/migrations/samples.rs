//! Des migrations d'essai, pour les tests seuls : la chaîne est vide au
//! schéma 1, et la mécanique se prouve sur des étapes qui n'existent pas.
//! Une renomme une clé, ce qu'une vraie migration fait ; une ajoute une clé
//! que le schéma courant ne connaît pas ; une échoue toujours, pour voir
//! qu'elle n'a pas été appelée.

use serde::de::Error as _;
use serde_json::Value;

use crate::error::Error;
use crate::migrations::Migration;

/// Renomme `metadata.title` en `metadata.name` : un fichier d'avant a un
/// `title`, le schéma d'aujourd'hui un `name`, et la migration travaille
/// sur la valeur brute sans connaître les types.
pub(crate) struct RenameTitle;

impl Migration for RenameTitle {
    fn from(&self) -> u32 {
        1
    }

    fn to(&self) -> u32 {
        2
    }

    fn apply(&self, mut value: Value) -> Result<Value, Error> {
        let missing = |field| Error::Migration {
            from: self.from(),
            to: self.to(),
            source: serde_json::Error::missing_field(field),
        };
        let metadata = value
            .get_mut("metadata")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| missing("metadata"))?;
        let title = metadata.remove("title").ok_or_else(|| missing("title"))?;
        metadata.insert("name".to_owned(), title);
        Ok(value)
    }
}

/// Ajoute `flag: true` à la racine — une clé que le schéma courant refuse,
/// pour ne servir qu'à la valeur, jamais au typage.
pub(crate) struct AddFlag;

impl Migration for AddFlag {
    fn from(&self) -> u32 {
        2
    }

    fn to(&self) -> u32 {
        3
    }

    fn apply(&self, mut value: Value) -> Result<Value, Error> {
        if let Value::Object(fields) = &mut value {
            fields.insert("flag".to_owned(), Value::Bool(true));
        }
        Ok(value)
    }
}

/// Échoue à chaque appel : si son erreur sort, elle a été appelée. Au
/// schéma 999, celui que les tests du lecteur écrivent dans un fichier
/// trop récent : la chaîne la jouerait sur ce fichier, si la version ne
/// le refusait pas avant.
pub(crate) struct Poison;

impl Migration for Poison {
    fn from(&self) -> u32 {
        999
    }

    fn to(&self) -> u32 {
        1000
    }

    fn apply(&self, _: Value) -> Result<Value, Error> {
        Err(Error::Migration {
            from: self.from(),
            to: self.to(),
            source: serde_json::Error::custom("appelée"),
        })
    }
}
