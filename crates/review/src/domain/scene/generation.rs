//! Ce que le catalogue dit d'un média généré (SV-512, SV-513) : sa recette
//! — l'extension, le générateur, les valeurs — et où en est sa génération,
//! tels que la carte « Généré par … » de l'inspecteur et la liste des
//! médias les montrent.
//!
//! **Le catalogue le dit sans un appel de plus** : chaque ligne d'un média
//! généré porte `generated`, celle de `media_list` comme celle de la
//! ressource du projet. La fenêtre relit le projet tant qu'une génération
//! tourne (`follow.rs`), et la progression avance d'une lecture à l'autre.
//!
//! **Une progression se garde en pour mille**, un temps en millisecondes :
//! la scène se compare à la scène d'avant, et un flottant n'a pas d'égalité
//! qui tienne. Le reste à attendre s'estime ici, à la façon d'une barre de
//! copie de fichiers : le temps passé, au prorata de ce qui reste.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::Timecode;

/// La plus petite part faite d'où le reste s'estime : en deçà, le temps de
/// lancement du générateur pèse plus que son rythme.
const ESTIMATED_FROM: u16 = 20;

/// Un média généré, tel que le catalogue le dit.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Wire")]
pub struct Generation {
    /// Le nom de l'extension qui le génère.
    pub extension: String,
    /// L'identifiant de son générateur.
    pub generator: String,
    /// Le nom du générateur, si l'extension est là pour le dire.
    pub title: Option<String>,
    /// Ce que le générateur produit : `video`, `video_alpha`, `audio` ou
    /// `image`.
    pub output: String,
    /// Une valeur par paramètre, sous son nom.
    pub values: BTreeMap<String, Value>,
    /// La durée que la recette demande.
    pub duration: Timecode,
    /// Où en est sa génération.
    pub making: Making,
    /// Pourquoi il ne se régénère pas, l'extension absente ou inactive.
    pub unavailable: Option<String>,
}

/// Où en est la génération d'un média.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Making {
    /// Le fichier de la recette est servi.
    Ready,
    /// Il se génère.
    Generating {
        /// La part faite, en pour mille.
        permille: u16,
        /// Depuis quand, en millisecondes.
        elapsed_ms: u64,
    },
    /// La génération a échoué, pour cette raison ; le fichier d'avant
    /// reste servi s'il y en a un.
    Failed(String),
    /// Aucun fichier encore.
    NeverGenerated,
    /// Le fichier d'une autre recette est servi, et rien ne le régénère.
    Stale,
}

impl Generation {
    /// Vrai tant qu'il se génère.
    #[must_use]
    pub const fn generating(&self) -> bool {
        matches!(self.making, Making::Generating { .. })
    }
}

impl Making {
    /// Ce qui reste à attendre, au rythme de ce qui est fait ; `None` hors
    /// d'une génération, ou trop tôt pour le dire.
    #[must_use]
    pub fn remaining(&self) -> Option<Duration> {
        let Self::Generating {
            permille,
            elapsed_ms,
        } = *self
        else {
            return None;
        };
        if permille < ESTIMATED_FROM {
            return None;
        }
        let left = u64::from(1_000_u16.saturating_sub(permille));
        Some(Duration::from_millis(
            elapsed_ms * left / u64::from(permille),
        ))
    }
}

/// `generated` tel que le serveur l'écrit (`tools/media/recipe/report.rs`) ;
/// ce que la fenêtre ne lit pas en est ignoré.
#[derive(Deserialize)]
struct Wire {
    extension: String,
    generator: String,
    #[serde(default)]
    title: Option<String>,
    output: String,
    #[serde(default)]
    values: BTreeMap<String, Value>,
    duration: Timecode,
    state: String,
    #[serde(default)]
    progress: Option<f64>,
    #[serde(default)]
    elapsed: Option<f64>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    unavailable: Option<String>,
}

impl TryFrom<Wire> for Generation {
    type Error = String;

    fn try_from(wire: Wire) -> Result<Self, String> {
        let making = match wire.state.as_str() {
            "ready" => Making::Ready,
            "generating" => Making::Generating {
                permille: thousandths(wire.progress.unwrap_or(0.0)),
                elapsed_ms: millis(wire.elapsed.unwrap_or(0.0)),
            },
            "failed" => Making::Failed(wire.reason.unwrap_or_default()),
            "never_generated" => Making::NeverGenerated,
            "stale" => Making::Stale,
            other => return Err(format!("état de génération inconnu : {other}")),
        };
        Ok(Self {
            extension: wire.extension,
            generator: wire.generator,
            title: wire.title,
            output: wire.output,
            values: wire.values,
            duration: wire.duration,
            making,
            unavailable: wire.unavailable,
        })
    }
}

/// Une part de 0 à 1 en pour mille, bornée.
fn thousandths(part: f64) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bornée de 0 à 1000 avant la conversion"
    )]
    let permille = (part.clamp(0.0, 1.0) * 1_000.0).round() as u16;
    permille
}

/// Des secondes en millisecondes, un temps négatif ramené à zéro.
fn millis(seconds: f64) -> u64 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positif, et une génération dure au plus trente minutes"
    )]
    let ms = (seconds.max(0.0) * 1_000.0).round() as u64;
    ms
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn read(state: &serde_json::Value) -> Result<Generation, serde_json::Error> {
        let mut wire = json!({
            "extension": "graphes", "generator": "barres", "output": "video_alpha",
            "values": { "title": "Budget" }, "duration": "5/1",
            "duration_display": "00:00:05.000", "regenerable": true,
        });
        if let (Some(wire), Some(state)) = (wire.as_object_mut(), state.as_object()) {
            wire.extend(state.clone());
        }
        serde_json::from_value(wire)
    }

    #[test]
    fn a_generation_in_flight_is_read_in_thousandths_and_milliseconds() -> TestResult {
        let read = read(&json!({ "state": "generating", "progress": 0.25, "elapsed": 3.0 }))?;
        let making = Making::Generating {
            permille: 250,
            elapsed_ms: 3_000,
        };
        assert_eq!(read.making, making);
        assert!(read.generating());
        Ok(())
    }

    #[test]
    fn a_failure_keeps_its_reason() -> TestResult {
        let read = read(&json!({ "state": "failed", "reason": "pycairo manque" }))?;
        assert_eq!(read.making, Making::Failed("pycairo manque".into()));
        Ok(())
    }

    #[test]
    fn an_unknown_state_is_refused() {
        assert!(read(&json!({ "state": "peut-être" })).is_err());
    }

    /// Un quart fait en trois secondes : neuf de plus.
    #[test]
    fn what_remains_is_the_time_spent_in_proportion() {
        let making = Making::Generating {
            permille: 250,
            elapsed_ms: 3_000,
        };
        assert_eq!(making.remaining(), Some(Duration::from_secs(9)));
    }

    #[test]
    fn nothing_is_estimated_before_two_percent() {
        let making = Making::Generating {
            permille: 10,
            elapsed_ms: 3_000,
        };
        assert_eq!(making.remaining(), None);
    }
}
