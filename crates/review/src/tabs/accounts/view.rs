//! Les vues Publier et File d'attente de Diffusion (SV-372, SV-409) : la
//! barre d'état et Actualiser ; ce que le dernier geste a donné ; les clés
//! refusées ; puis, pour Publier, les comptes à cocher et la publication
//! (`compose.rs`), pour la File d'attente, les posts (`queue.rs`).

use egui::{Button, Color32, Grid, RichText, Ui};

use super::Accounts;
use crate::buffer::stamp;
use crate::connector::Keychain;
use crate::publish::Desk;
use crate::tabs::network;
use crate::window::style;

/// Ce qui a réussi : la teinte de la barre des onglets.
pub(super) const GOOD: Color32 = Color32::from_rgb(79, 209, 165);

/// La vue Publier.
pub(super) fn publish(ui: &mut Ui, accounts: &mut Accounts, keys: &Keychain) {
    let Some(desk) = head(ui, accounts, keys) else {
        return;
    };
    channels(ui, accounts, &desk);
    ui.add_space(12.0);
    super::compose::show(ui, accounts, keys);
}

/// La vue File d'attente.
pub(super) fn queue(ui: &mut Ui, accounts: &mut Accounts, keys: &Keychain) {
    let Some(desk) = head(ui, accounts, keys) else {
        return;
    };
    super::queue::show(ui, accounts, keys, &desk);
}

/// L'état des appels partis et Actualiser, ce qui a été dit, et les clés
/// refusées ; les comptes et les posts une fois lus.
fn head(ui: &mut Ui, accounts: &mut Accounts, keys: &Keychain) -> Option<Desk> {
    ui.horizontal(|ui| {
        let idle = accounts.reading.is_none();
        if ui.add_enabled(idle, Button::new("Actualiser")).clicked() {
            accounts.refresh(keys);
        }
        ui.label(RichText::new(state(accounts)).color(style::MUTED));
    });
    ui.add_space(12.0);
    if let Some((good, text)) = &accounts.told {
        let color = if *good { GOOD } else { style::TOLD };
        ui.label(RichText::new(text).color(color));
        ui.add_space(8.0);
    }
    let desk = accounts.desk.clone()?;
    packs(ui, &desk);
    Some(desk)
}

/// Ce qui court, et l'heure du bureau montré : un bureau gardé reste daté
/// pendant qu'il se met à jour (SV-416).
fn state(accounts: &Accounts) -> String {
    let reading = accounts.reading.is_some();
    if accounts.sending.is_some() {
        return "Publication en cours…".to_owned();
    }
    match (accounts.desk(), reading) {
        (None, true) => "Lecture en cours…".to_owned(),
        (None, false) => String::new(),
        (Some((_, at)), _) => {
            let update = if reading { " · mise à jour…" } else { "" };
            format!("Lu {}{update}", stamp(at))
        }
    }
}

/// Les clés que Buffer a refusées, ou qu'il n'a pas jointes.
fn packs(ui: &mut Ui, desk: &Desk) {
    for pack in &desk.packs {
        if let Some(error) = &pack.error {
            let said = format!("Clé {} : {error}", pack.key + 1);
            ui.label(RichText::new(said).color(style::TOLD));
        }
    }
}

/// Les comptes, à cocher pour la publication.
fn channels(ui: &mut Ui, accounts: &mut Accounts, desk: &Desk) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Comptes reliés");
        if desk.accounts.is_empty() {
            ui.label(RichText::new("Aucun compte relié à ces clés.").color(style::MUTED));
        }
        Grid::new("comptes-relies")
            .num_columns(4)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                for account in &desk.accounts {
                    let mut checked = accounts.form.chosen.contains(&account.id);
                    let usable = !account.disconnected;
                    if ui
                        .add_enabled(usable, egui::Checkbox::new(&mut checked, &account.name))
                        .changed()
                    {
                        if checked {
                            accounts.form.chosen.insert(account.id.clone());
                        } else {
                            accounts.form.chosen.remove(&account.id);
                        }
                    }
                    network::badge(ui, &account.network);
                    ui.label(RichText::new(&account.pack).color(style::MUTED));
                    let state = if account.disconnected {
                        "déconnecté"
                    } else {
                        ""
                    };
                    ui.label(RichText::new(state).color(style::TOLD));
                    ui.end_row();
                }
            });
    });
}
