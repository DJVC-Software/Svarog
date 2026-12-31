//! Ce qui se détache : les onglets de la barre, et les quatre panneaux de
//! l'écran de montage.

use egui::{Vec2, ViewportId, vec2};
use serde::{Deserialize, Serialize};

use crate::tabs::Tab;

/// Un onglet, ou un panneau du montage, qui peut avoir sa fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pane {
    /// L'onglet Montage, l'écran de montage entier.
    Editing,
    /// L'onglet Diffusion.
    Broadcast,
    /// L'onglet Convertisseur.
    Converter,
    /// L'onglet Réglages.
    Settings,
    /// Le panneau de gauche : Médias, Bibliothèque, Textes, Transitions,
    /// Contrôle, Extensions.
    Sources,
    /// Le moniteur et son transport.
    Monitor,
    /// La timeline.
    Timeline,
    /// L'inspecteur.
    Inspector,
}

/// Les panneaux du montage, dans l'ordre où le menu les donne.
pub(crate) const PANELS: [Pane; 4] = [
    Pane::Monitor,
    Pane::Timeline,
    Pane::Sources,
    Pane::Inspector,
];

impl Pane {
    /// Ce que l'onglet `tab` devient détaché.
    #[must_use]
    pub(crate) const fn of(tab: Tab) -> Self {
        match tab {
            Tab::Editing => Self::Editing,
            Tab::Broadcast => Self::Broadcast,
            Tab::Converter => Self::Converter,
            Tab::Settings => Self::Settings,
        }
    }

    /// L'onglet qu'il est, s'il en est un.
    #[must_use]
    pub(crate) const fn tab(self) -> Option<Tab> {
        match self {
            Self::Editing => Some(Tab::Editing),
            Self::Broadcast => Some(Tab::Broadcast),
            Self::Converter => Some(Tab::Converter),
            Self::Settings => Some(Tab::Settings),
            _ => None,
        }
    }

    /// Son nom, dans les menus et le titre de sa fenêtre.
    #[must_use]
    pub(crate) const fn name(self) -> &'static str {
        match self.tab() {
            Some(tab) => tab.name(),
            None => match self {
                Self::Sources => "Sources",
                Self::Monitor => "Moniteur",
                Self::Timeline => "Timeline",
                _ => "Inspecteur",
            },
        }
    }

    /// Vrai s'il peut se masquer (SV-467) : un panneau du montage, sauf
    /// la timeline, sans laquelle il n'y a plus rien à monter.
    #[must_use]
    pub(crate) const fn maskable(self) -> bool {
        matches!(self, Self::Sources | Self::Monitor | Self::Inspector)
    }

    /// Le titre de sa fenêtre native : « Svarog — Diffusion ».
    #[must_use]
    pub(crate) fn title(self) -> String {
        format!("Svarog — {}", self.name())
    }

    /// La taille de sa fenêtre à la première ouverture, en points : celle
    /// où son contenu tient sans défiler.
    #[must_use]
    pub(crate) const fn size(self) -> Vec2 {
        match self {
            Self::Editing => vec2(1_440.0, 860.0),
            Self::Broadcast => vec2(1_280.0, 820.0),
            Self::Converter | Self::Settings => vec2(960.0, 720.0),
            Self::Sources | Self::Inspector => vec2(380.0, 760.0),
            Self::Monitor => vec2(1_120.0, 720.0),
            Self::Timeline => vec2(1_440.0, 380.0),
        }
    }

    /// La plus petite taille de sa fenêtre : une cible de 24 points et
    /// son libellé tiennent encore (`docs/design/README.md` § 5).
    #[must_use]
    pub(crate) const fn least(self) -> Vec2 {
        match self {
            Self::Sources | Self::Inspector => vec2(240.0, 320.0),
            Self::Timeline => vec2(480.0, 200.0),
            _ => vec2(480.0, 320.0),
        }
    }

    /// L'identifiant de son viewport, le même d'une image à l'autre.
    #[must_use]
    pub(crate) fn viewport(self) -> ViewportId {
        ViewportId::from_hash_of(("svarog-fenetre", self))
    }
}
