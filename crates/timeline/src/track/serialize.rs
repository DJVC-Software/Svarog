//! Ce qui s'écrit d'une piste : ses champs, les clips et les calques en
//! listes triées, les transitions par coupe.
//!
//! Les index par instant ne s'écrivent pas : la clé d'un clip est sa
//! `position`, celle d'un calque son `range.start`, et une clé écrite à part
//! pourrait les contredire. Une transition garde sa coupe, que rien d'autre
//! ne porte. La relecture passe par les écritures de la piste — `add_clip`,
//! `set_transition`, `add_layer` — et refuse ce qu'elles refusent : un
//! fichier n'a pas plus de droits qu'une opération. La même forme se relit
//! aussi sans ces règles ([`Track::unvalidated`]), pour qu'un rapport les
//! nomme toutes (`validate`) plutôt que d'arrêter sur la première.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clip::Clip;
use crate::duck::Duck;
use crate::error::Error;
use crate::ids::TrackId;
use crate::pan::Pan;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::track::{Track, TrackKind};
use crate::transition::Transition;
use crate::volume::Volume;

/// Ce qui s'écrit d'une [`Track`], sous le nom du type.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Track", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "muette, verrouillée, en solo, synthétique, guide : cinq réglages indépendants"
)]
pub(crate) struct Stored {
    pub(super) id: TrackId,
    pub(super) kind: TrackKind,
    pub(super) name: String,
    pub(super) muted: bool,
    pub(super) locked: bool,
    /// Tu à sa valeur par défaut : une piste dont personne n'a touché le
    /// volume s'écrit comme avant qu'il n'existe.
    #[serde(default, skip_serializing_if = "Volume::is_unity")]
    pub(super) volume: Volume,
    /// Tus hors solo et au centre, comme le volume (SV-413).
    #[serde(default, skip_serializing_if = "is_false")]
    pub(super) solo: bool,
    #[serde(default, skip_serializing_if = "Pan::is_center")]
    pub(super) pan: Pan,
    /// Tu sans ducking (SV-414).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) duck: Option<Duck>,
    /// Tu hors marquage, comme le solo (SV-474).
    #[serde(default, skip_serializing_if = "is_false")]
    pub(super) synthetic: bool,
    /// Tu hors guide (SV-485) : un projet d'avant se relit sans guide.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(super) guide: bool,
    pub(super) clips: Vec<Clip>,
    pub(super) transitions: BTreeMap<Timecode, Transition>,
    pub(super) layers: Vec<TextLayer>,
}

impl From<Track> for Stored {
    fn from(track: Track) -> Self {
        Self {
            id: track.id,
            kind: track.kind,
            name: track.name,
            muted: track.muted,
            locked: track.locked,
            volume: track.volume,
            solo: track.solo,
            pan: track.pan,
            duck: track.duck,
            synthetic: track.synthetic,
            guide: track.guide,
            clips: track.clips.into_values().collect(),
            transitions: track.transitions,
            layers: track.layers.into_values().collect(),
        }
    }
}

impl TryFrom<Stored> for Track {
    type Error = Error;

    /// Rejoue les écritures dans l'ordre où leurs règles se lisent : les
    /// clips, puis les transitions, dont la règle lit les clips de leur
    /// coupe, puis les calques. La première écriture refusée arrête la
    /// lecture avec l'erreur de sa règle.
    fn try_from(stored: Stored) -> Result<Self, Error> {
        let mut track = Self::new(stored.id, stored.kind, stored.name);
        track.muted = stored.muted;
        track.locked = stored.locked;
        track.volume = stored.volume;
        track.solo = stored.solo;
        track.pan = stored.pan;
        track.duck = stored.duck;
        track.synthetic = stored.synthetic;
        track.guide = stored.guide;
        for clip in stored.clips {
            track.add_clip(clip)?;
        }
        for (at, transition) in stored.transitions {
            track.set_transition(at, transition)?;
        }
        for layer in stored.layers {
            track.add_layer(layer)?;
        }
        Ok(track)
    }
}

/// Vrai hors solo ; par référence, comme `serde` l'appelle.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "la signature que serde appelle"
)]
const fn is_false(on: &bool) -> bool {
    !*on
}

#[cfg(test)]
pub(super) mod tests;
