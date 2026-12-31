//! Un flux du conteneur, et ce qui l'empêche de se jouer.
//!
//! Chaque flux est décrit par ce que le moteur en fait — codec, dimensions
//! et cadence pour l'image, fréquence et canaux pour le son, langue pour les
//! sous-titres — et rien du format interne de l'outil qui sonde. Les
//! étiquettes de couleur suivent les noms de l'ITU-T H.273, champ par champ,
//! parce qu'un fichier n'en porte souvent qu'une partie.

use serde::{Deserialize, Serialize};
use svarog_timeline::FrameRate;

/// Un flux du conteneur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Stream {
    /// Images.
    Video {
        /// Nom du codec : `h264`, `hevc`, `prores`, `av1`, `vp9`…
        codec: String,
        /// Largeur de l'image, en pixels, strictement positive.
        width: u32,
        /// Hauteur de l'image, en pixels, strictement positive.
        height: u32,
        /// Cadence, rationnelle : `24000/1001`, jamais `23.976`.
        frame_rate: FrameRate,
        /// Format des pixels décodés : `yuv420p`, `yuv422p10le`, `rgba`…
        pixel_format: String,
        /// Étiquettes de couleur ; `None` quand le flux n'en porte aucune.
        color: Option<ColorInfo>,
    },
    /// Son.
    Audio {
        /// Nom du codec : `aac`, `opus`, `pcm_s16le`, `flac`…
        codec: String,
        /// Échantillons par seconde et par canal, strictement positif.
        sample_rate: u32,
        /// Nombre de canaux, strictement positif.
        channels: u8,
        /// Disposition des canaux : `mono`, `stereo`, `5.1`… ; `None` quand
        /// le conteneur ne la nomme pas.
        layout: Option<String>,
        /// Langue ISO 639-2 (`fra`, `srp`) ; `None` sans étiquette ou en
        /// `und`. C'est ce qui distingue les pistes d'une livraison
        /// multilingue.
        language: Option<String>,
    },
    /// Sous-titres.
    Subtitle {
        /// Nom du codec : `subrip`, `ass`, `mov_text`, `webvtt`…
        codec: String,
        /// Langue, code ISO 639-2 (`fra`, `eng`) ; `None` quand le
        /// conteneur ne l'étiquette pas ou la dit indéterminée.
        language: Option<String>,
    },
}

/// Étiquettes de couleur d'un flux vidéo, par les noms de l'ITU-T H.273
/// (`bt709`, `bt2020`, `smpte170m`…).
///
/// Chaque champ est `None` quand le flux ne l'étiquette pas : la conversion
/// choisit alors son défaut, elle ne devine pas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ColorInfo {
    /// Primaires : `bt709`, `bt2020`, `bt470bg`…
    pub primaries: Option<String>,
    /// Fonction de transfert : `bt709`, `smpte2084`, `arib-std-b67`…
    pub transfer: Option<String>,
    /// Matrice YUV → RGB : `bt709`, `bt470bg`, `smpte170m`, `bt2020nc`…
    pub matrix: Option<String>,
    /// Plage des valeurs.
    pub range: Option<ColorRange>,
}

/// Plage des valeurs d'un flux vidéo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ColorRange {
    /// Vidéo : 16–235 sur 8 bits ; le noir n'est pas 0.
    Limited,
    /// Pleine : 0–255 sur 8 bits.
    Full,
}

impl Stream {
    /// Ce qui empêche de jouer ce flux, s'il y a lieu ; c'est
    /// [`MediaInfo::new`](crate::MediaInfo::new) qui le demande et refuse.
    pub(super) fn defect(&self) -> Option<String> {
        match self {
            Self::Video {
                codec,
                width,
                height,
                ..
            } if *width == 0 || *height == 0 => Some(format!(
                "flux vidéo {codec} : résolution nulle {width}x{height}"
            )),
            Self::Audio {
                codec, channels: 0, ..
            } => Some(format!("flux audio {codec} sans canal")),
            Self::Audio {
                codec,
                sample_rate: 0,
                ..
            } => Some(format!(
                "flux audio {codec} sans fréquence d'échantillonnage"
            )),
            Self::Video { .. } | Self::Audio { .. } | Self::Subtitle { .. } => None,
        }
    }
}
