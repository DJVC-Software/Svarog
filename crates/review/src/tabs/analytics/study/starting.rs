//! Les posts qui démarrent, dans la Vue d'ensemble (SV-459) : ceux d'une
//! heure à sept jours, leurs vues du moment, leur prévision à J+7 et leur
//! pastille, ceux qui démarrent fort d'abord. Rien s'il n'y en a pas.

use egui::{Grid, RichText, Ui};

use super::super::figures::count;
use super::early::{age, badge};
use super::table::abridged;
use crate::buffer::Account;
use crate::insight::Archive;
use crate::insight::engine::{Sample, Study};
use crate::tabs::network;
use crate::window::style;

/// Les posts montrés, au plus.
const SHOWN: usize = 6;
/// Le texte d'un post, en caractères.
const TEXT: usize = 40;

/// La carte des posts jeunes de `study`.
pub(super) fn show(ui: &mut Ui, study: &Study, archive: &Archive, accounts: &[Account]) {
    let mut young: Vec<&Sample> = study
        .samples
        .iter()
        .filter(|s| s.forecast.is_some())
        .collect();
    if young.is_empty() {
        return;
    }
    let centile = |s: &Sample| s.forecast.as_ref().and_then(|f| f.centile).unwrap_or(-1.0);
    young.sort_by(|a, b| centile(b).total_cmp(&centile(a)).then(b.at.cmp(&a.at)));
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Posts qui démarrent");
        Grid::new("posts-qui-demarrent")
            .num_columns(7)
            .spacing([20.0, 8.0])
            .show(ui, |ui| {
                for head in ["Réseau", "Compte", "Texte", "Âge", "Vues", "À J+7", ""] {
                    ui.label(RichText::new(head).size(style::DETAIL).color(style::MUTED));
                }
                ui.end_row();
                for sample in young.iter().take(SHOWN) {
                    row(ui, sample, archive, accounts);
                }
            });
    });
    ui.add_space(16.0);
}

/// La ligne d'un post jeune.
fn row(ui: &mut Ui, sample: &Sample, archive: &Archive, accounts: &[Account]) {
    network::badge(ui, &sample.network);
    let name = accounts
        .iter()
        .find(|account| account.id == sample.account)
        .map_or(sample.account.as_str(), |account| account.name.as_str());
    ui.label(name);
    let whole = archive
        .entries
        .iter()
        .find(|entry| entry.key == sample.key)
        .map(|entry| entry.post.sheet.text.as_str())
        .unwrap_or_default();
    let text = abridged(whole, TEXT);
    let shown = ui.label(RichText::new(&text).color(style::MUTED));
    if text != whole {
        shown.on_hover_text(whole);
    }
    let Some(forecast) = &sample.forecast else {
        return;
    };
    ui.label(RichText::new(age(forecast.age)).color(style::MUTED));
    ui.label(count(sample.views));
    let views = ui.label(RichText::new(format!("≈ {}", count(forecast.views))).strong());
    if let Some((low, high)) = forecast.range {
        views.on_hover_text(format!(
            "8 fois sur 10 entre {} et {} vues à J+7.",
            count(low),
            count(high)
        ));
    }
    ui.horizontal(|ui| badge(ui, sample));
    ui.end_row();
}
