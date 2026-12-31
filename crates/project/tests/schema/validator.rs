//! Le juge des épreuves du schéma publié : un validateur JSON Schema réel.
//!
//! `boon` et non un contrôle écrit ici. Deux raisons mesurables : `pattern`
//! en JSON Schema est de l'ECMA-262 et non du `regex` de Rust, et un contrôle
//! maison partagerait le bogue du schéma qu'il juge — il dirait oui là où le
//! schéma dit oui, pour la même mauvaise raison.

use std::error::Error as StdError;

use boon::{Compiler, SchemaIndex, Schemas};
use serde_json::Value;

type R<T> = Result<T, Box<dyn StdError>>;

/// L'identité sous laquelle le schéma est compilé ; aucun `$id` n'est publié
/// (SV-173 décidera où le fichier est servi), donc les épreuves en posent une.
const URI: &str = "svarog:///schema.json";

/// Un schéma compilé, et ce qu'il dit d'une valeur.
pub struct Validator {
    schemas: Schemas,
    index: SchemaIndex,
}

impl Validator {
    /// Le schéma entier : ce qui juge un fichier de projet.
    pub fn whole(schema: &str) -> R<Self> {
        Self::at(serde_json::from_str(schema)?, URI)
    }

    /// Un seul `$def` : ce qui juge un scalaire contre son motif.
    pub fn of_def(schema: &str, def: &str) -> R<Self> {
        Self::at(
            serde_json::from_str(schema)?,
            &format!("{URI}#/$defs/{def}"),
        )
    }

    /// Le schéma entier, déjà en valeur : ce qui permet d'en éteindre un `$def`
    /// avant de compiler.
    pub fn of_value(schema: Value) -> R<Self> {
        Self::at(schema, URI)
    }

    fn at(value: Value, location: &str) -> R<Self> {
        let mut schemas = Schemas::new();
        let mut compiler = Compiler::new();
        compiler.add_resource(URI, value)?;
        let index = compiler.compile(location, &mut schemas)?;
        Ok(Self { schemas, index })
    }

    /// `true` quand le schéma accepte le texte.
    ///
    /// Un texte qui n'est pas du JSON est refusé : le lecteur du dépôt le
    /// refuse aussi, et les deux sont alors d'accord sans rien apprendre.
    pub fn accepts(&self, text: &str) -> bool {
        serde_json::from_str::<Value>(text).is_ok_and(|value| self.accepts_value(&value))
    }

    /// `true` quand le schéma accepte la valeur.
    pub fn accepts_value(&self, value: &Value) -> bool {
        self.schemas.validate(value, self.index).is_ok()
    }

    /// Ce que le schéma reproche à la valeur, une phrase par ligne ; vide
    /// quand il l'accepte. C'est ce qu'une épreuve rouge doit montrer.
    pub fn refusals(&self, value: &Value) -> String {
        match self.schemas.validate(value, self.index) {
            Ok(()) => String::new(),
            Err(error) => format!("{error}"),
        }
    }
}
