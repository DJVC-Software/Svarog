//! Les extensions actives du projet ouvert (SV-407, ADR 0019) : la
//! fenêtre les tient, et les lâche avec elle, ce qui les tue.
//!
//! **Elles se servent d'un onglet** (SV-408) : « Extensions », à côté des
//! médias et de la bibliothèque dans le panneau de gauche, montre leurs
//! outils et leurs formulaires (`panel.rs`, `form.rs`) ; le panneau
//! qu'une extension déclare (SV-498) y est une carte, ou un onglet à lui
//! (`page.rs`), fait de blocs que la fenêtre dessine (`blocks.rs`,
//! `chart.rs`).

mod blocks;
mod chart;
mod form;
mod frames;
mod page;
pub(super) mod panel;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use egui::Ui;

use super::grip::Hand;
use super::library::Catalog;
use super::screen::{Ask, Parts};
use super::{Window, library, shelves, tabs};
use crate::domain::Phase;
use crate::extension::{Bench, Found, Here, Offers, Place};
use frames::Looking;
use svarog_timeline::Timecode;

/// Les extensions du projet, l'onglet qui les montre, et ce qui est tapé
/// dans leurs formulaires.
#[derive(Debug)]
pub(super) struct Lab {
    bench: Bench,
    /// Vrai quand l'onglet Extensions est celui du panneau de gauche.
    pub(super) open: bool,
    /// Le rang de l'extension dont l'onglet est ouvert (SV-498).
    page: Option<usize>,
    /// Les formulaires, par rang d'extension et nom d'outil.
    sheets: HashMap<(usize, String), panel::Sheet>,
}

impl Window {
    /// Les extensions que le binaire a lancées pour le projet de cette
    /// fenêtre.
    pub fn extend(&mut self, bench: Bench) {
        self.offers = bench.offers.clone();
        self.extensions = Some(Lab::new(bench));
    }

    /// Relance les extensions du projet sur `actives`, leur code relu
    /// (SV-498) ; leurs formulaires repartent de leurs schémas, qui ont pu
    /// changer. Rien sans extension lancée : le projet est alors servi
    /// sur stdio, où aucune ne monterait.
    pub fn reload_extensions(&mut self, actives: Vec<Found>) {
        if let Some(lab) = &mut self.extensions {
            self.offers = Offers::of(&actives);
            lab.bench.reload(actives);
            lab.sheets.clear();
            lab.page = None;
        }
    }
}

impl Lab {
    fn new(bench: Bench) -> Self {
        Self {
            bench,
            open: false,
            page: None,
            sheets: HashMap::new(),
        }
    }

    /// Ses onglets : Extensions, et ceux que ses extensions déclarent.
    pub(super) fn tabs(&mut self) -> tabs::Lab<'_> {
        let pages = self
            .bench
            .reports()
            .into_iter()
            .enumerate()
            .filter_map(|(index, (manifest, _))| {
                let pane = manifest.pane.as_ref()?;
                (pane.place == Place::Tab).then(|| (index, pane.title.clone()))
            })
            .collect();
        tabs::Lab {
            open: &mut self.open,
            page: &mut self.page,
            pages,
        }
    }
}

/// Le panneau de gauche quand des extensions sont lancées : ses onglets,
/// et celui qui est ouvert.
pub(super) fn left(ui: &mut Ui, catalog: &Catalog<'_>, parts: &mut Parts<'_>) -> Option<Ask> {
    let here = here(parts.sight.playhead, parts.hand);
    let looking = Looking {
        album: parts.album,
        scene: match parts.phase {
            Phase::Attached(desk) => Some(desk.scene()),
            _ => None,
        },
        playhead: parts.sight.playhead,
    };
    let lab = parts.extensions.as_deref_mut()?;
    if let Some(index) = lab.page {
        page::tab(ui, lab, index, (&here, &looking));
        return None;
    }
    if lab.open {
        panel::show(ui, lab, (&here, &looking));
        return None;
    }
    match parts.shelves.as_deref_mut() {
        Some(shelves) if shelves.open => shelves::show(ui, shelves),
        _ => library::untitled(ui, catalog, parts.hand),
    }
}

/// Ce que la fenêtre montre maintenant, pour l'objet `svarog` d'un appel.
fn here(playhead: Timecode, hand: &Hand) -> Here {
    Here {
        playhead: format!("{}/{}", playhead.num(), playhead.den()),
        selection: hand.chosen().into_iter().map(|id| id.0).collect(),
    }
}
