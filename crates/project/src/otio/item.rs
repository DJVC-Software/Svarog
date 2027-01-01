//! Les enfants d'une piste OTIO, tels que le format les écrit : `Clip.1`,
//! `Gap.1`, `Transition.1`, et ce qu'un clip référence — un fichier
//! (`ExternalReference.1`), rien (`MissingReference.1`), un générateur
//! (`GeneratorReference.1`) — ou ce qu'il subit (`LinearTimeWarp.1`).
//!
//! Chaque structure est le schéma OTIO, champ pour champ, dans l'ordre où
//! sa bibliothèque les écrit, `OTIO_SCHEMA` en tête ; `metadata` est
//! l'objet libre du format, où l'export range sous `svarog` ce qu'OTIO ne
//! sait pas porter. `Clip.1`, et non `Clip.2` : le premier se lit par
//! toute version d'OTIO — les plus récentes le montent en `Clip.2` à la
//! lecture —, le second seulement depuis la 0.15, et Resolve comme
//! Kdenlive embarquent la bibliothèque de leur époque.

use serde::Serialize;
use serde_json::Value;

use super::marker::Marker;
use super::time::{RationalTime, TimeRange};

/// Un enfant de piste : sans étiquette, chacun porte son `OTIO_SCHEMA`.
/// Le clip est en boîte, il pèse deux fois un trou.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum Item {
    Clip(Box<Clip>),
    /// Un bloc imbriqué (SV-525, `nest.rs`).
    Stack(Box<super::nest::Stack>),
    Gap(Gap),
    Transition(Transition),
}

/// `Clip.1` : `source_range` est la partie jouée de la référence, sa
/// durée celle que le clip occupe sur la piste.
#[derive(Debug, Serialize)]
pub(super) struct Clip {
    #[serde(rename = "OTIO_SCHEMA")]
    pub(super) schema: &'static str,
    pub(super) metadata: Value,
    pub(super) name: String,
    pub(super) source_range: TimeRange,
    pub(super) effects: Vec<LinearTimeWarp>,
    pub(super) markers: Vec<Marker>,
    pub(super) enabled: bool,
    pub(super) media_reference: MediaReference,
}

impl Clip {
    pub(super) const SCHEMA: &'static str = "Clip.1";
}

/// `Gap.1` : du temps sans rien.
#[derive(Debug, Serialize)]
pub(super) struct Gap {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: &'static str,
    source_range: TimeRange,
    effects: Vec<LinearTimeWarp>,
    markers: Vec<Marker>,
    enabled: bool,
}

impl Gap {
    pub(super) fn over(source_range: TimeRange) -> Self {
        Self {
            schema: "Gap.1",
            metadata: Value::Object(serde_json::Map::new()),
            name: "",
            source_range,
            effects: Vec::new(),
            markers: Vec::new(),
            enabled: true,
        }
    }
}

/// `Transition.1` : entre deux items, sans durée propre ; `in_offset`
/// mord sur le sortant, `out_offset` sur l'entrant.
#[derive(Debug, Serialize)]
pub(super) struct Transition {
    #[serde(rename = "OTIO_SCHEMA")]
    pub(super) schema: &'static str,
    pub(super) metadata: Value,
    pub(super) name: &'static str,
    #[serde(rename = "transition_type")]
    pub(super) kind: &'static str,
    pub(super) in_offset: RationalTime,
    pub(super) out_offset: RationalTime,
}

impl Transition {
    pub(super) const SCHEMA: &'static str = "Transition.1";
}

/// Ce qu'un clip joue.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum MediaReference {
    /// `ExternalReference.1` : un fichier, par son URL.
    External {
        #[serde(rename = "OTIO_SCHEMA")]
        schema: &'static str,
        metadata: Value,
        name: String,
        available_range: Option<TimeRange>,
        target_url: String,
    },
    /// `MissingReference.1` : un média que le projet ne connaît pas.
    Missing {
        #[serde(rename = "OTIO_SCHEMA")]
        schema: &'static str,
        metadata: Value,
        name: &'static str,
        available_range: Option<TimeRange>,
    },
    /// `GeneratorReference.1` : une image produite, pas lue — un calque
    /// texte.
    Generator {
        #[serde(rename = "OTIO_SCHEMA")]
        schema: &'static str,
        metadata: Value,
        name: String,
        available_range: Option<TimeRange>,
        generator_kind: &'static str,
        parameters: Value,
    },
}

impl MediaReference {
    pub(super) const EXTERNAL: &'static str = "ExternalReference.1";
    pub(super) const MISSING: &'static str = "MissingReference.1";
    pub(super) const GENERATOR: &'static str = "GeneratorReference.1";
}

/// `LinearTimeWarp.1`, le seul effet écrit : la vitesse de lecture d'un
/// clip, `time_scalar` fois la normale.
#[derive(Debug, Serialize)]
pub(super) struct LinearTimeWarp {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: &'static str,
    effect_name: &'static str,
    time_scalar: f64,
}

impl LinearTimeWarp {
    pub(super) fn new(time_scalar: f64) -> Self {
        Self {
            schema: "LinearTimeWarp.1",
            metadata: Value::Object(serde_json::Map::new()),
            name: "",
            effect_name: "",
            time_scalar,
        }
    }
}
