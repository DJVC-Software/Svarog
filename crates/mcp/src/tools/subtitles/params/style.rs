//! Le style d'un sous-titre incrusté, tel que `subtitles_set` le reçoit
//! sous `mode: "burn_in"`, et le style du domaine qu'il nomme.

use std::num::NonZeroU32;

use rmcp::schemars;
use serde::Deserialize;
use svarog_project::SubtitleStyle;

use crate::error::ToolError;
use crate::tools::text_layer::PresetParams;

use super::super::heights::{HeightParams, heights};
use super::super::karaoke::KaraokeParams;

/// Style d'un sous-titre incrusté, en pixels de l'image rendue.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::subtitles) struct Style {
    /// Nom de la police, tel que fontconfig la nomme sur le poste du
    /// serveur. Introuvable, le rendu en prend une autre plutôt que de
    /// n'écrire rien.
    pub(in crate::tools::subtitles) font: String,
    /// Hauteur de la police, en pixels de l'image rendue ; zéro est
    /// refusé.
    pub(in crate::tools::subtitles) size: NonZeroU32,
    /// Distance entre le bas du texte et le bas de l'image, en pixels.
    pub(in crate::tools::subtitles) margin: u32,
    /// Modèle de style du texte — couleurs, contour, ombre, fond, gras —,
    /// les mêmes que ceux de `text_layer_edit` ; aucun par défaut : blanc
    /// contouré de noir.
    #[serde(default)]
    pub(in crate::tools::subtitles) preset: Option<PresetParams>,
    /// Les mots montrés par groupes, le mot prononcé surligné ;
    /// aucun par défaut : la réplique entière, d'une couleur.
    #[serde(default)]
    pub(in crate::tools::subtitles) karaoke: Option<KaraokeParams>,
    /// La hauteur des répliques par passage, `[{ from, to, y }]`, `y` le
    /// bas du texte en pour cent de la hauteur depuis le haut : une
    /// réplique prend celle du passage où elle commence, pour toute sa
    /// durée ; hors de tout passage, `margin`. Une hauteur pour une seule
    /// réplique : un passage de son début à sa fin. Vide par défaut.
    #[serde(default)]
    pub(in crate::tools::subtitles) positions: Vec<HeightParams>,
}

impl Style {
    /// Le style du domaine que ce membre nomme.
    pub(super) fn domain(&self) -> Result<SubtitleStyle, ToolError> {
        Ok(SubtitleStyle {
            font: self.font.clone(),
            size: self.size,
            margin: self.margin,
            preset: self.preset.map(PresetParams::preset),
            karaoke: self
                .karaoke
                .as_ref()
                .map(KaraokeParams::karaoke)
                .transpose()?,
            positions: heights(&self.positions)?,
        })
    }
}
