//! Les modèles de style et les placements prêts à la frontière (SV-423),
//! en `snake_case` (ADR 0007), chacun traduit vers le domaine par un
//! `match` sans joker.
//!
//! Le modèle sert aussi aux sous-titres incrustés (`subtitles_set`), qui
//! le lisent sous le même nom et dans les mêmes mots.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Placement, TextPreset};

/// Un modèle de style prêt : il garde la police, le corps et
/// l'alignement, et règle couleurs, contour, ombre, fond et gras en
/// proportion du corps.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PresetParams {
    /// Blanc, gras, contour noir d'un quinzième du corps, ombre douce.
    Tiktok,
    /// Blanc, contour cyan, ombre magenta floue.
    Neon,
    /// Blanc sur un fond noir à 70 %, avec sa marge.
    ClassicSubtitle,
    /// Jaune, gras, contour noir et ombre douce.
    YoutubeTitle,
    /// Blanc, une ombre légère.
    Minimal,
    /// Blanc, gras, contour noir d'un quinzième du corps, ombre douce : le
    /// sous-titre des épisodes.
    Episode,
    /// Texte presque noir sur un fond jaune plein aux coins arrondis,
    /// bordé de noir, sans contour ni ombre : l'étiquette « STEP 1 ».
    Badge,
    /// Texte presque noir sur une gélule blanche pleine, sans contour ni
    /// ombre.
    Pill,
}

/// Un placement prêt : une ancre et une position.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::text_layer) enum PlacementParams {
    /// Le haut du bloc au dixième de la hauteur, centré.
    Top,
    /// Le centre du bloc au tiers de la hauteur.
    UpperThird,
    /// Le centre du bloc au centre de l'image.
    Center,
    /// Le centre du bloc aux deux tiers de la hauteur.
    LowerThird,
    /// Le bas du bloc aux neuf dixièmes de la hauteur, centré.
    Bottom,
}

impl PresetParams {
    /// Le modèle du domaine.
    pub(crate) const fn preset(self) -> TextPreset {
        match self {
            Self::Tiktok => TextPreset::Tiktok,
            Self::Neon => TextPreset::Neon,
            Self::ClassicSubtitle => TextPreset::ClassicSubtitle,
            Self::YoutubeTitle => TextPreset::YoutubeTitle,
            Self::Minimal => TextPreset::Minimal,
            Self::Episode => TextPreset::Episode,
            Self::Badge => TextPreset::Badge,
            Self::Pill => TextPreset::Pill,
        }
    }
}

/// Le nom d'un modèle dans les mots de l'outil, pour une réponse.
pub(crate) const fn preset_name(preset: TextPreset) -> &'static str {
    match preset {
        TextPreset::Tiktok => "tiktok",
        TextPreset::Neon => "neon",
        TextPreset::ClassicSubtitle => "classic_subtitle",
        TextPreset::YoutubeTitle => "youtube_title",
        TextPreset::Minimal => "minimal",
        TextPreset::Episode => "episode",
        TextPreset::Badge => "badge",
        TextPreset::Pill => "pill",
    }
}

impl PlacementParams {
    /// Le placement du domaine.
    pub(in crate::tools::text_layer) const fn placement(self) -> Placement {
        match self {
            Self::Top => Placement::Top,
            Self::UpperThird => Placement::UpperThird,
            Self::Center => Placement::Center,
            Self::LowerThird => Placement::LowerThird,
            Self::Bottom => Placement::Bottom,
        }
    }
}
