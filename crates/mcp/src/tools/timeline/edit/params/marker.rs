//! Les deux opérations des marqueurs : `set_marker`, `remove_marker`
//! (SV-272).
//!
//! **`set_marker` pose, et ne remplace pas.**
//! [`Editor::add_marker`](svarog_timeline::Editor::add_marker) reçoit un
//! marqueur entier et refuse un identifiant déjà porté
//! (`duplicate_marker`) ; le domaine n'a pas d'écriture qui remplace un
//! marqueur en un pas. L'identifiant n'est
//! donc pas un paramètre : l'outil le tire du générateur de la timeline, et
//! la réponse le rend dans `created_marker_ids`. Changer un marqueur, c'est
//! le retirer puis en poser un autre, deux pas.
//!
//! La table des couleurs est la seconde écriture de celle qu'`items.rs`
//! rend à la lecture, comme `TransitionKindParams` l'est des formes d'un
//! fondu : ce qui les tient ensemble est une épreuve, chaque couleur posée
//! par cet outil et relue par `timeline_inspect` (`edit/tests/marking.rs`).

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{MarkerColor, Timecode};

use crate::error::ToolError;
use crate::tools::rhythm::{Snap, SnapTo};
use crate::tools::{ids, time};

use super::Op;

/// Paramètres de `set_marker`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SetMarkerParams {
    /// Instant marqué : `"num/den"` (`"12/1"`) ou `"HH:MM:SS.mmm"`. Un
    /// marqueur n'appartient à aucune piste, et l'instant n'a pas à tomber
    /// sur une trame.
    at: String,
    /// Pose `at` sur la trame la plus proche (`frame`, SV-474), ou sur le
    /// repère le plus proche de la musique (`beat`, `bar`, `drop`), comme
    /// `insert`. Aucun par défaut.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Titre court, montré sur la règle de temps.
    label: String,
    /// Catégorie visuelle.
    color: MarkerColorParams,
    /// Texte libre : la note de l'agent ou du relecteur ; aucune par
    /// défaut.
    #[serde(default)]
    note: Option<String>,
}

/// Paramètres de `remove_marker`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct RemoveMarkerParams {
    /// Marqueur retiré, forme décimale de l'identifiant que `set_marker` a
    /// rendu ou que `timeline_inspect` liste.
    marker_id: String,
}

/// Couleur d'un marqueur : une catégorie, pas une valeur RVB.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline::edit) enum MarkerColorParams {
    /// Rouge.
    Red,
    /// Orange.
    Orange,
    /// Jaune.
    Yellow,
    /// Vert.
    Green,
    /// Cyan.
    Cyan,
    /// Bleu.
    Blue,
    /// Violet.
    Purple,
    /// Blanc.
    White,
}

/// Le marqueur à poser, sans l'identifiant que l'éditeur tirera.
pub(in crate::tools::timeline::edit) struct PendingMarker {
    /// Instant marqué.
    pub(in crate::tools::timeline::edit) at: Timecode,
    /// Titre court.
    pub(in crate::tools::timeline::edit) label: String,
    /// Catégorie visuelle.
    pub(in crate::tools::timeline::edit) color: MarkerColor,
    /// Note libre.
    pub(in crate::tools::timeline::edit) note: Option<String>,
}

impl SetMarkerParams {
    /// La pose, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_time` sur l'instant.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let snap = Snap::read(self.snap, None)?;
        Ok(Op::SetMarker(PendingMarker {
            at: time::read(&self.at, "at")?,
            label: self.label,
            color: self.color.color(),
            note: self.note,
        })
        .snapped(snap))
    }
}

impl RemoveMarkerParams {
    /// Le retrait, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le marqueur.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::RemoveMarker(ids::read(&self.marker_id, "marker_id")?))
    }
}

impl MarkerColorParams {
    /// La couleur du domaine.
    const fn color(&self) -> MarkerColor {
        match self {
            Self::Red => MarkerColor::Red,
            Self::Orange => MarkerColor::Orange,
            Self::Yellow => MarkerColor::Yellow,
            Self::Green => MarkerColor::Green,
            Self::Cyan => MarkerColor::Cyan,
            Self::Blue => MarkerColor::Blue,
            Self::Purple => MarkerColor::Purple,
            Self::White => MarkerColor::White,
        }
    }
}
