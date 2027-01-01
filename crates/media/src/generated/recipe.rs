//! La recette d'un média généré (SV-512, ADR 0021) : une extension, un de
//! ses générateurs, des valeurs jugées contre lui, et la durée, la cadence
//! et la taille du média qu'elle produit.
//!
//! **La clé de cache hache tout ce qui change le fichier produit** : la
//! recette, la version de l'extension, et le contenu de chaque fichier
//! d'entrée — un CSV réécrit sous le même nom donne un autre graphe, donc
//! une autre clé. Une recette inchangée a la même clé, et ne régénère
//! rien.

use std::collections::BTreeMap;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use svarog_timeline::{FrameRate, Timecode};

use super::anchor;
use super::param::ParamKind;
use super::spec::{self, GeneratorSpec, Output};
use crate::domain::Error;

/// Combien de caractères hexadécimaux une clé garde : 128 bits.
const KEY_LENGTH: usize = 32;

/// Ce qu'un média généré est : de quoi le refaire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Recipe {
    /// Le nom de l'extension qui le génère.
    pub extension: String,
    /// L'identifiant du générateur dans l'extension.
    pub generator: String,
    /// Ce que le générateur produit, tel qu'il l'a déclaré à la pose.
    pub output: Output,
    /// Une valeur jugée par paramètre, sous son nom.
    pub values: BTreeMap<String, Value>,
    /// La durée du média produit.
    pub duration: Timecode,
    /// La cadence de ses images.
    pub frame_rate: FrameRate,
    /// La largeur de ses images, en pixels.
    pub width: u32,
    /// La hauteur de ses images, en pixels.
    pub height: u32,
}

/// Ce qu'on demande d'une recette : des valeurs, sous le nom de leur
/// paramètre, et peut-être une durée.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    /// Les valeurs données ; un paramètre absent garde la sienne.
    pub values: Map<String, Value>,
    /// La durée demandée, en secondes décimales ; absente, elle ne change
    /// pas.
    pub duration: Option<String>,
}

/// Une valeur refusée, et le paramètre qui la refuse.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("paramètre « {param} » : {reason}")]
pub struct ValueError {
    /// Le paramètre, ou `duration`.
    pub param: String,
    /// Pourquoi, en clair.
    pub reason: String,
}

impl GeneratorSpec {
    /// La recette de ce générateur de l'extension `extension`, ses
    /// valeurs par défaut remplacées par celles d'`asked`.
    ///
    /// # Errors
    ///
    /// [`ValueError`] pour un paramètre inconnu ou une valeur hors de ce
    /// qu'il admet, la durée comprise.
    pub fn recipe(&self, extension: &str, asked: &Asked) -> Result<Recipe, ValueError> {
        let fresh = Recipe {
            extension: extension.to_owned(),
            generator: self.id.clone(),
            output: self.output,
            values: self
                .params
                .iter()
                .map(|param| (param.name.clone(), param.default.clone()))
                .collect(),
            duration: self.duration,
            frame_rate: self.frame_rate,
            width: self.width,
            height: self.height,
        };
        self.retune(&fresh, asked)
    }

    /// `recipe`, réglée par `asked` : ses autres valeurs gardées et
    /// rejugées, celles d'un paramètre que le générateur n'a plus
    /// oubliées, celles d'un paramètre nouveau mises à leur défaut.
    ///
    /// # Errors
    ///
    /// [`ValueError`], comme [`GeneratorSpec::recipe`] ; une valeur gardée
    /// que le générateur n'admet plus compte comme une valeur donnée.
    pub fn retune(&self, recipe: &Recipe, asked: &Asked) -> Result<Recipe, ValueError> {
        if let Some(unknown) = asked
            .values
            .keys()
            .find(|name| !self.params.iter().any(|param| &param.name == *name))
        {
            return Err(ValueError {
                param: unknown.clone(),
                reason: format!("inconnu du générateur « {} »", self.id),
            });
        }
        let mut values = BTreeMap::new();
        for param in &self.params {
            let given = asked
                .values
                .get(&param.name)
                .or_else(|| recipe.values.get(&param.name))
                .unwrap_or(&param.default);
            let judged = param.judge(given).map_err(|reason| ValueError {
                param: param.name.clone(),
                reason,
            })?;
            values.insert(param.name.clone(), judged);
        }
        let duration = match asked.duration.as_deref() {
            Some(text) => spec::duration(text).map_err(|reason| ValueError {
                param: "duration".into(),
                reason,
            })?,
            None => recipe.duration,
        };
        Ok(Recipe {
            values,
            duration,
            ..recipe.clone()
        })
    }
}

impl Recipe {
    /// La clé du fichier que cette recette produit avec l'extension en
    /// `version`, dont `spec` est le générateur, pour un projet rangé dans
    /// `dir`. Un fichier d'entrée relatif y est lu, mais c'est sa forme
    /// écrite que la clé hache : un projet déplacé garde ses clés
    /// (`anchor.rs`).
    ///
    /// # Errors
    ///
    /// [`Error::Unreadable`] si un fichier d'entrée ne se lit pas.
    pub fn key(&self, spec: &GeneratorSpec, version: &str, dir: &Path) -> Result<String, Error> {
        let mut hasher = blake3::Hasher::new();
        let written = serde_json::json!({ "recipe": self, "version": version });
        hasher.update(written.to_string().as_bytes());
        for text in self.files(spec) {
            hasher.update(text.as_bytes());
            let path = anchor::resolve(text, dir);
            let read = |source| Error::Unreadable {
                path: path.clone(),
                source,
            };
            let mut file = File::open(&path).map_err(read)?;
            io::copy(&mut file, &mut hasher).map_err(read)?;
        }
        let mut key = hasher.finalize().to_hex().to_string();
        key.truncate(KEY_LENGTH);
        Ok(key)
    }

    /// Les fichiers d'entrée de la recette, résolus contre `dir`, le
    /// dossier du projet : la valeur de chaque paramètre `file` de `spec`
    /// qui en a une, dans l'ordre des paramètres.
    ///
    /// Seuls ces paramètres-là : un texte qui ressemble à un chemin n'est
    /// pas un fichier d'entrée, et la frontière n'a jugé sous une racine
    /// que les valeurs des fichiers (docs/INGENIERIE.md § 7).
    #[must_use]
    pub fn inputs(&self, spec: &GeneratorSpec, dir: &Path) -> Vec<PathBuf> {
        self.files(spec)
            .map(|text| anchor::resolve(text, dir))
            .collect()
    }

    /// La valeur écrite de chaque paramètre `file` qui en a une.
    fn files<'a>(&'a self, spec: &'a GeneratorSpec) -> impl Iterator<Item = &'a str> {
        spec.params
            .iter()
            .filter(|param| matches!(param.kind, ParamKind::File { .. }))
            .filter_map(|param| self.values.get(&param.name)?.as_str())
    }
}
