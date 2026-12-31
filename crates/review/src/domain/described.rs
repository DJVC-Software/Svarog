//! Ce que `media_info` dit d'un média, tel que le panneau des médias le
//! montre quand le propriétaire en choisit un (SV-349) : son conteneur, sa
//! durée, et chacun de ses flux.
//!
//! La forme est celle du fil (`crates/mcp/src/tools/media/report.rs`),
//! lue pour ce qu'elle montre : les étiquettes de couleur, la disposition
//! des canaux et la langue d'un flux ne se lisent pas. Une sorte de flux
//! que le fil ajouterait ne se décode pas : la description est refusée
//! plutôt que montrée amputée.

use serde::Deserialize;
use svarog_timeline::{FrameRate, Timecode};

use super::Desk;

/// Un média décrit : son identifiant, et ce que la sonde en a dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    /// L'identifiant du média, tel que la fenêtre l'a demandé.
    pub media: String,
    /// Ce que la sonde en a dit.
    pub probe: Probe,
}

/// Ce que la sonde dit d'un média.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Probe {
    /// Le nom du conteneur : `mp4`, `matroska`, `wav`…
    pub container: String,
    /// Sa durée entière.
    pub duration: Timecode,
    /// Ses flux, dans l'ordre du conteneur.
    pub streams: Vec<Stream>,
}

/// Un flux d'un média.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Stream {
    /// Un flux d'images.
    Video {
        /// Son codec.
        codec: String,
        /// Sa largeur, en pixels.
        width: u32,
        /// Sa hauteur, en pixels.
        height: u32,
        /// Sa cadence.
        frame_rate: FrameRate,
    },
    /// Un flux de son.
    Audio {
        /// Son codec.
        codec: String,
        /// Sa fréquence d'échantillonnage, en hertz.
        sample_rate: u32,
        /// Son nombre de canaux.
        channels: u8,
    },
    /// Un flux de sous-titres.
    Subtitle {
        /// Son codec.
        codec: String,
    },
}

impl Desk {
    /// Le dernier média que la fenêtre a fait décrire, `None` avant le
    /// premier.
    #[must_use]
    pub fn described(&self) -> Option<&Described> {
        self.aside.described.as_ref()
    }
}
