//! La page Réglages (SV-369) : les onglets, leur rang dans la barre, et
//! ceux qu'on cache. Les clés Buffer et le site Svarog, qui ne servaient
//! qu'à eux, sont dans Connexions de Diffusion (SV-409) ; les extensions,
//! leur commande et leur activation, ont leur carte (SV-407). L'aimant de
//! la timeline choisit ce qu'il prend de la musique (SV-452). Les
//! fournisseurs de génération ont la leur (SV-471), les connecteurs de
//! publication la carte Comptes (SV-495).

use egui::{Button, Checkbox, Grid, RichText, ScrollArea, Ui};

use crate::domain::MusicSnap;

use super::Tabs;
use super::broadcast::Broadcast;
use super::config::{Tab, TabsConfig};
use crate::extension::{Catalog, Found, Outlets};
use crate::provider::Providers;
use crate::window::style;

/// Les cartes de la page que d'autres tiennent.
pub(super) struct Elsewhere<'a> {
    pub extensions: &'a mut Catalog,
    pub providers: Option<&'a mut Providers>,
    /// Les connecteurs de Diffusion, pour la carte Comptes.
    pub broadcast: &'a Broadcast,
}

impl Tabs {
    /// Les extensions actives à relancer dans le projet ouvert, si
    /// Recharger a été cliqué depuis la dernière fois (SV-498).
    pub fn take_reload(&mut self) -> Option<Vec<Found>> {
        self.extensions.take_reload()
    }

    /// Les connecteurs d'extension de Diffusion remplacés par ceux de
    /// `outlets`, que Recharger vient de refaire (SV-507) : un connecteur
    /// activé paraît dans Réglages › Comptes et Connexions, un désactivé
    /// s'en va, sans relancer la fenêtre.
    pub fn replug(&mut self, outlets: &Outlets) {
        self.broadcast.replug(outlets);
    }
}

/// La page ; vrai si le réglage des onglets vient de changer.
pub(super) fn show(ui: &mut Ui, config: &mut TabsConfig, elsewhere: Elsewhere<'_>) -> bool {
    ScrollArea::vertical()
        .show(ui, |ui| {
            ui.set_max_width(640.0);
            ui.add_space(8.0);
            ui.label(RichText::new("Réglages").size(20.0).strong());
            ui.add_space(12.0);
            let changed = style::card()
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    style::heading(ui, "Onglets");
                    ui.label(
                        RichText::new(
                            "Leur ordre dans la barre de gauche, et ceux qu'elle montre.",
                        )
                        .color(style::MUTED),
                    );
                    ui.add_space(8.0);
                    rows(ui, config)
                })
                .inner;
            ui.add_space(12.0);
            let snapped = style::card()
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    snapping(ui, config)
                })
                .inner;
            ui.add_space(12.0);
            cards(ui, elsewhere);
            changed || snapped
        })
        .inner
}

/// Les cartes des comptes (SV-495), des fournisseurs (SV-471), s'il y en
/// a, et des extensions.
fn cards(ui: &mut Ui, elsewhere: Elsewhere<'_>) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        elsewhere.broadcast.linked(ui);
    });
    ui.add_space(12.0);
    if let Some(providers) = elsewhere.providers {
        style::card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            providers.settings(ui);
        });
        ui.add_space(12.0);
    }
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        elsewhere.extensions.settings(ui);
    });
}

/// La carte de l'aimant : temps, mesures ou rien ; vrai si le choix
/// vient de changer.
fn snapping(ui: &mut Ui, config: &mut TabsConfig) -> bool {
    style::heading(ui, "Timeline");
    ui.label(
        RichText::new("Ce que l'aimant prend de la musique quand on glisse.").color(style::MUTED),
    );
    ui.add_space(8.0);
    let mut chosen = config.snap();
    ui.horizontal(|ui| {
        ui.label("Aimanter sur");
        for snap in MusicSnap::ALL {
            ui.radio_value(&mut chosen, snap, snap.name());
        }
    });
    let changed = chosen != config.snap();
    config.set_snap(chosen);
    changed
}

/// Une ligne par onglet : montré ou non, et le faire monter ou descendre.
fn rows(ui: &mut Ui, config: &mut TabsConfig) -> bool {
    let all: Vec<(Tab, bool)> = config.rows().collect();
    let mut change: Option<Change> = None;
    // Le raccourci suit le rang dans la barre, où les cachés manquent.
    let mut rank = 0;
    Grid::new("onglets-reglage")
        .num_columns(4)
        .spacing([12.0, 8.0])
        .show(ui, |ui| {
            for (index, (tab, hidden)) in all.iter().enumerate() {
                if !hidden {
                    rank += 1;
                }
                let place = Place {
                    index,
                    rank,
                    last: index + 1 == all.len(),
                };
                if let Some(asked) = row(ui, *tab, *hidden, &place) {
                    change = Some(asked);
                }
            }
        });
    let Some(change) = change else {
        return false;
    };
    match change {
        Change::Hide(tab, hidden) => config.set_hidden(tab, hidden),
        Change::Down(index) => config.swap_down(index),
    }
    true
}

/// Où une ligne se trouve : son rang dans la liste et dans la barre.
struct Place {
    index: usize,
    rank: usize,
    last: bool,
}

/// La ligne de `tab` ; ce qu'un clic y demande.
fn row(ui: &mut Ui, tab: Tab, hidden: bool, place: &Place) -> Option<Change> {
    let mut change = None;
    let mut shown = !hidden;
    let check = ui.add_enabled(tab.hideable(), Checkbox::new(&mut shown, tab.name()));
    if check.changed() {
        change = Some(Change::Hide(tab, !shown));
    }
    if ui
        .add_enabled(place.index > 0, Button::new("Monter"))
        .clicked()
    {
        change = place.index.checked_sub(1).map(Change::Down);
    }
    if ui
        .add_enabled(!place.last, Button::new("Descendre"))
        .clicked()
    {
        change = Some(Change::Down(place.index));
    }
    let key = if hidden {
        String::new()
    } else {
        format!("Ctrl+{}", place.rank)
    };
    ui.label(RichText::new(key).color(style::MUTED));
    ui.end_row();
    change
}

/// Ce qu'un clic de la page demande.
enum Change {
    Hide(Tab, bool),
    /// L'onglet de ce rang échange sa place avec le suivant.
    Down(usize),
}
