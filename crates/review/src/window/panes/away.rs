//! Ce que le tableau de l'image détache du montage : les panneaux partis
//! dans leur fenêtre, ceux masqués, et celui qui prend alors le centre.

use egui::Ui;

use super::super::header;
use super::SIDE;
use crate::split::{PANELS, Pane, Placement, Screens, board};

/// Les panneaux du montage qui ont leur fenêtre, et les écrans où elles
/// s'ouvrent ; aucun sans onglets autour.
#[derive(Debug, Default)]
pub(in crate::window) struct Away {
    pub(super) windows: Vec<Placement>,
    /// Les panneaux masqués (SV-467), ni ici ni dans une fenêtre.
    masked: Vec<Pane>,
    pub(super) screens: Screens,
    /// Vrai avec les onglets autour : les panneaux ont leur en-tête.
    split: bool,
}

impl Away {
    /// Ce que le tableau de l'image détache du montage.
    pub(in crate::window) fn read(ctx: &egui::Context) -> Self {
        let Some(board) = board::read(ctx) else {
            return Self::default();
        };
        let windows = board.layout.windows().iter();
        Self {
            windows: windows
                .filter(|placement| placement.pane.tab().is_none())
                .copied()
                .collect(),
            masked: PANELS
                .into_iter()
                .filter(|pane| board.layout.masks(*pane))
                .collect(),
            screens: board.screens,
            split: true,
        }
    }

    /// Vrai si `pane` est dans la principale : ni dans sa fenêtre, ni
    /// masqué.
    pub(in crate::window) fn home(&self, pane: Pane) -> bool {
        let detached = self.windows.iter().any(|placement| placement.pane == pane);
        !detached && !self.masked.contains(&pane)
    }

    /// Vrai si au moins un panneau a sa fenêtre.
    pub(in crate::window) fn any(&self) -> bool {
        !self.windows.is_empty()
    }

    /// La largeur de la principale à partir de laquelle l'écran large
    /// tient : `wide`, moins ce que les panneaux de côté partis libèrent.
    pub(in crate::window) fn wide_from(&self, wide: f32) -> f32 {
        let sides = [Pane::Sources, Pane::Inspector];
        let gone = sides.iter().filter(|pane| !self.home(**pane));
        gone.fold(wide, |wide, _| wide - SIDE)
    }

    /// L'en-tête de `pane` dans la principale, s'il peut se détacher.
    pub(in crate::window) fn header(&self, ui: &mut Ui, pane: Pane) {
        if self.split {
            header::show(ui, pane);
        }
    }

    /// Le panneau qui prend le centre de la principale.
    pub(super) fn central(&self) -> Option<Pane> {
        [
            Pane::Monitor,
            Pane::Timeline,
            Pane::Sources,
            Pane::Inspector,
        ]
        .into_iter()
        .find(|pane| self.home(*pane))
    }
}
